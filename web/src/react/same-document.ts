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
    for (let index = 0; index < a.byteLength; index++) {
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
    if (Array.isArray(a)) {
        return (
            Array.isArray(b) &&
            a.length === b.length &&
            a.every((item, index) => sameDocument(item, b[index]))
        )
    }
    if (Array.isArray(b) || !isPlainObject(a) || !isPlainObject(b)) {
        return false
    }
    const keys = Reflect.ownKeys(a)
    return (
        keys.length === Reflect.ownKeys(b).length &&
        keys.every(
            (key) =>
                Object.hasOwn(b, key) &&
                sameDocument(Reflect.get(a, key), Reflect.get(b, key)),
        )
    )
}
