import type { PdfBytes } from './Types/render-result.ts'

/**
 * The bindings return fresh buffers backed by an `ArrayBuffer` (a Node.js
 * `Buffer` or a copy out of WebAssembly memory); this states it for the
 * types and copies anything else.
 */
export const pdfBytes = (bytes: Uint8Array): PdfBytes =>
    bytes.buffer instanceof ArrayBuffer
        ? (bytes as PdfBytes)
        : new Uint8Array(bytes)
