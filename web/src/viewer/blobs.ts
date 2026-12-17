// Apart from `source.ts`, because the canvas preview does not need its loader.
import type { ViewerMergeFile } from './Types/protocol.ts'
import type { PdfMergeSource } from './Types/viewer.ts'

export function blobPart(bytes: Uint8Array): Uint8Array<ArrayBuffer> {
    return bytes.buffer instanceof ArrayBuffer
        ? (bytes as Uint8Array<ArrayBuffer>)
        : new Uint8Array(bytes)
}

/** Copies a PDF to merge, so later changes to its bytes do not reach it. */
export function mergeFile(source: PdfMergeSource): ViewerMergeFile {
    const { pdf, pages: selection } =
        typeof source === 'object' && source !== null && 'pdf' in source
            ? source
            : { pdf: source, pages: undefined }
    const pages = selection && [...selection]
    if (pdf instanceof Blob) return { pdf, pages }
    if (!(pdf instanceof Uint8Array || pdf instanceof ArrayBuffer))
        throw new TypeError(
            'a PDF to merge must be a Blob, a Uint8Array or an ArrayBuffer',
        )
    return {
        pdf: new Blob([pdf instanceof Uint8Array ? blobPart(pdf) : pdf]),
        pages,
    }
}
