// `usePdf` renders when its document changes in content, not in identity:
// a component that renders `usePdf(<Invoice invoice={invoice} />)` creates
// a new element every time, including after the hook's own state changes.
// Comparing the trees keeps that from rendering in a loop.
import { isValidElement } from 'react'
import { equalBytes } from '../engine/bytes.ts'

function isPlainObject(value: object): boolean {
    const prototype: unknown = Object.getPrototypeOf(value)
    return prototype === Object.prototype || prototype === null
}

function bytesOf(value: object): Uint8Array | undefined {
    if (value instanceof ArrayBuffer) return new Uint8Array(value)
    if (ArrayBuffer.isView(value)) {
        return new Uint8Array(value.buffer, value.byteOffset, value.byteLength)
    }
    return undefined
}

/** How a component reads the bytes, such as the signed numbers of `Int8Array`. */
function numbersOf(value: object): string {
    return value instanceof ArrayBuffer || value instanceof Uint8Array
        ? 'bytes'
        : Object.prototype.toString.call(value)
}

/**
 * Whether two render inputs describe the same document: elements with the
 * same component types, keys and equal props, IR nodes with equal fields, bytes
 * (images, fonts) with equal content, and dates with equal timestamps.
 * Functions, promises and other objects compare by identity. `active` holds
 * the pairs around `a` and `b`, for the calls of this function to itself.
 */
export function sameDocument(
    a: unknown,
    b: unknown,
    active: object[] = [],
): boolean {
    if (Object.is(a, b)) return true
    if (
        typeof a !== 'object' ||
        typeof b !== 'object' ||
        a === null ||
        b === null
    ) {
        return false
    }
    if (isValidElement(a) && isValidElement(b)) {
        // React's other fields are those of its development build.
        return (
            a.type === b.type &&
            a.key === b.key &&
            sameDocument(a.props, b.props, active)
        )
    }
    if (a instanceof Date && b instanceof Date) {
        // Two invalid dates are equal too.
        return Object.is(a.getTime(), b.getTime())
    }
    const bytes = bytesOf(a)
    if (bytes !== undefined) {
        const other = bytesOf(b)
        return (
            other !== undefined &&
            numbersOf(a) === numbersOf(b) &&
            equalBytes(bytes, other)
        )
    }
    const array = Array.isArray(a)
    if (
        array !== Array.isArray(b) ||
        (!array && (!isPlainObject(a) || !isPlainObject(b)))
    ) {
        return false
    }
    // A repeated pair on the current path closes a cycle. A shared subtree
    // reached along a different path still gets compared at that position.
    for (let index = active.length - 2; index >= 0; index -= 2) {
        if (active[index] === a && active[index + 1] === b) return true
    }
    active.push(a, b)
    let same: boolean
    if (array) {
        const other = b as unknown[]
        same =
            a.length === other.length &&
            a.every((item, index) => sameDocument(item, other[index], active))
    } else {
        const keys = Reflect.ownKeys(a)
        same =
            keys.length === Reflect.ownKeys(b).length &&
            keys.every(
                (key) =>
                    Object.hasOwn(b, key) &&
                    sameDocument(
                        Reflect.get(a, key),
                        Reflect.get(b, key),
                        active,
                    ),
            )
    }
    active.length -= 2
    return same
}
