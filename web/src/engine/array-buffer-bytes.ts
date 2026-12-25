// Apart from `bytes.ts`, which the entry of `PdfPreview` loads at once.

/**
 * `bytes` as a view of an `ArrayBuffer`, as `Blob`, transfers and `PdfBytes`
 * need it: the view itself when it is one already (the bindings return fresh
 * buffers), otherwise a copy, for example of a `SharedArrayBuffer`.
 */
export function arrayBufferBytes(bytes: Uint8Array): Uint8Array<ArrayBuffer> {
    return bytes.buffer instanceof ArrayBuffer
        ? (bytes as Uint8Array<ArrayBuffer>)
        : new Uint8Array(bytes)
}
