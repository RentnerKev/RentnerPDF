// Byte buffer primitives shared by the engine, the React path and signing.
// Dependency-free, so every entry point can import it.

let utf8: TextEncoder | undefined

/** The shared UTF-8 encoder, created on first use. */
export function utf8Encoder(): TextEncoder {
    return (utf8 ??= new TextEncoder())
}

/**
 * Whether two byte views hold the same bytes. Compares a word at a time when
 * both views start at a word of their buffer, as they nearly always do.
 */
export function equalBytes(left: Uint8Array, right: Uint8Array): boolean {
    const length = left.byteLength
    if (length !== right.byteLength) return false
    let index = 0
    if (((left.byteOffset | right.byteOffset) & 3) === 0) {
        const words = Math.floor(length / 4)
        const leftWords = new Uint32Array(left.buffer, left.byteOffset, words)
        const rightWords = new Uint32Array(
            right.buffer,
            right.byteOffset,
            words,
        )
        for (; index < words; index += 1) {
            if (leftWords[index] !== rightWords[index]) return false
        }
        index *= 4
    }
    for (; index < length; index += 1) {
        if (left[index] !== right[index]) return false
    }
    return true
}

/**
 * Joins `chunks` into one buffer of `length` bytes. Returns the first chunk
 * itself when it already holds all of them.
 */
export function concatBytes<Backing extends ArrayBufferLike>(
    chunks: readonly Uint8Array<Backing>[],
    length = chunks.reduce((sum, chunk) => sum + chunk.length, 0),
): Uint8Array<Backing> | Uint8Array<ArrayBuffer> {
    const first = chunks[0]
    if (first?.length === length) return first
    const bytes = new Uint8Array(length)
    let offset = 0
    for (const chunk of chunks) {
        bytes.set(chunk, offset)
        offset += chunk.length
    }
    return bytes
}
