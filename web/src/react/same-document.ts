// `usePdf` renders when its document changes in content, not in identity:
// a component that renders `usePdf(<Invoice invoice={invoice} />)` creates
// a new element every time, including after the hook's own state changes.
// Comparing the trees keeps that from rendering in a loop.

const isPlainObject = (value: object): boolean => {
    const prototype: unknown = Object.getPrototypeOf(value)
    return prototype === Object.prototype || prototype === null
}

const bytesOf = (value: object): Uint8Array | undefined => {
    if (value instanceof ArrayBuffer) return new Uint8Array(value)
    if (ArrayBuffer.isView(value)) {
        return new Uint8Array(value.buffer, value.byteOffset, value.byteLength)
    }
    return undefined
}

const sameBytes = (a: Uint8Array, b: Uint8Array): boolean => {
    if (a.byteLength !== b.byteLength) return false
    let index = 0
    if (a.byteLength >= 4 && a.byteOffset % 4 === 0 && b.byteOffset % 4 === 0) {
        const length = Math.floor(a.byteLength / 4)
        const left = new Uint32Array(a.buffer, a.byteOffset, length)
        const right = new Uint32Array(b.buffer, b.byteOffset, length)
        for (let word = 0; word < length; word++) {
            if (left[word] !== right[word]) return false
        }
        index = length * 4
    }
    for (; index < a.byteLength; index++) {
        if (a[index] !== b[index]) return false
    }
    return true
}

/**
 * Whether two render inputs describe the same document: elements with the
 * same component types and equal props, IR nodes with equal fields, bytes
 * (images, fonts) with equal content, and dates with equal timestamps.
 * Functions, promises and other
 * objects compare by identity.
 */
export function sameDocument(a: unknown, b: unknown): boolean {
    return equal(a, b)
}

function equal(a: unknown, b: unknown, parents?: object[]): boolean {
    if (Object.is(a, b)) return true
    if (
        typeof a !== 'object' ||
        typeof b !== 'object' ||
        a === null ||
        b === null
    ) {
        return false
    }
    if (a instanceof Date && b instanceof Date) {
        return Number.isNaN(a.getTime())
            ? Number.isNaN(b.getTime())
            : a.getTime() === b.getTime()
    }
    const bytes = bytesOf(a)
    if (bytes !== undefined) {
        const other = bytesOf(b)
        return other !== undefined && sameBytes(bytes, other)
    }
    const array = Array.isArray(a)
    if (
        array !== Array.isArray(b) ||
        (!array && (!isPlainObject(a) || !isPlainObject(b)))
    ) {
        return false
    }
    const active = parents ?? []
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
            a.every((item, index) => equal(item, other[index], active))
    } else {
        const keys = Reflect.ownKeys(a)
        same =
            keys.length === Reflect.ownKeys(b).length &&
            keys.every(
                (key) =>
                    Object.hasOwn(b, key) &&
                    equal(Reflect.get(a, key), Reflect.get(b, key), active),
            )
    }
    active.length -= 2
    return same
}
