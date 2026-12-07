// Byte-for-byte comparison of rendered PDFs.

/** Whether two buffers hold the same bytes. */
export const same = (a: Uint8Array, b: Uint8Array): boolean =>
    Buffer.compare(a, b) === 0
