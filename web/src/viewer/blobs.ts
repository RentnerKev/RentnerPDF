// Apart from `source.ts`, because the canvas preview does not need its loader.
import { arrayBufferBytes } from '../engine/array-buffer-bytes.ts'
import type { ViewerMergeFile } from './Types/protocol.types.ts'
import type { PdfMergeSource } from './Types/viewer.types.ts'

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
        pdf: new Blob([
            pdf instanceof Uint8Array ? arrayBufferBytes(pdf) : pdf,
        ]),
        pages,
    }
}

export async function readBlob(blob: Blob): Promise<Uint8Array> {
    return new Uint8Array(await blob.arrayBuffer())
}
