// What an application's `render` returns: a draw list or a PDF.
import { arrayBufferBytes } from '../engine/array-buffer-bytes.ts'
import { decodeText } from './reader.ts'
import type { PreviewAnswer } from './Types/session.types.ts'

export async function readAnswer(
    answer: PreviewAnswer,
): Promise<Uint8Array<ArrayBuffer>> {
    if (answer instanceof Uint8Array) return arrayBufferBytes(answer)
    if (answer instanceof ArrayBuffer) return new Uint8Array(answer)
    if ('ok' in answer && !answer.ok)
        throw new Error(`the preview request failed (HTTP ${answer.status})`)
    return new Uint8Array(await answer.arrayBuffer())
}

export function isPdf(bytes: Uint8Array): boolean {
    return decodeText(bytes.subarray(0, 5)) === '%PDF-'
}

export function pdfBlob(bytes: Uint8Array<ArrayBuffer>): Blob {
    return new Blob([bytes], { type: 'application/pdf' })
}

/** The version of a draw list; `undefined` for anything else. */
export function listVersion(bytes: Uint8Array): number | undefined {
    return bytes.length >= 6 && decodeText(bytes.subarray(0, 4)) === 'RPDL'
        ? (bytes[4] ?? 0) + (bytes[5] ?? 0) * 256
        : undefined
}
