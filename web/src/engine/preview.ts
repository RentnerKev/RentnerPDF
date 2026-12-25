// What `PdfPreview` has to know about the bytes of `renderPreview`.
import { arrayBufferBytes } from './array-buffer-bytes.ts'
import type { PdfBytes } from './Types/render-result.types.ts'

const local = new WeakSet<object>()

/**
 * Marks a preview as rendered by an engine of this realm or its worker. Such
 * an engine works on one preview after another, so a preview component does
 * not send it a second one before the first is done.
 */
export function localPreview(bytes: Uint8Array): PdfBytes {
    const preview = arrayBufferBytes(bytes)
    local.add(preview)
    return preview
}

export function isLocalPreview(bytes: object): boolean {
    return local.has(bytes)
}
