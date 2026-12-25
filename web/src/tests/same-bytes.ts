// Byte-for-byte comparison of rendered PDFs.

/** Whether two buffers hold the same bytes. */
export function same(a: Uint8Array, b: Uint8Array): boolean {
    return Buffer.compare(a, b) === 0
}
