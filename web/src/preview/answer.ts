// What an application's `render` returns: a draw list or a PDF.
import { decodeText } from './reader.ts'
import type { PreviewAnswer } from './Types/session.ts'

export async function readAnswer(
    answer: PreviewAnswer,
): Promise<Uint8Array<ArrayBuffer>> {
    if (answer instanceof Uint8Array)
        return answer.buffer instanceof ArrayBuffer
            ? (answer as Uint8Array<ArrayBuffer>)
            : new Uint8Array(answer)
    if (answer instanceof ArrayBuffer) return new Uint8Array(answer)
    if ('ok' in answer && !answer.ok)
        throw new Error(`the preview request failed (HTTP ${answer.status})`)
    return new Uint8Array(await answer.arrayBuffer())
}

export const isPdf = (bytes: Uint8Array): boolean =>
    decodeText(bytes.subarray(0, 5)) === '%PDF-'

export const pdfBlob = (bytes: Uint8Array<ArrayBuffer>): Blob =>
    new Blob([bytes], { type: 'application/pdf' })

/** The version of a draw list; `undefined` for anything else. */
export const listVersion = (bytes: Uint8Array): number | undefined =>
    bytes.length >= 6 && decodeText(bytes.subarray(0, 4)) === 'RPDL'
        ? (bytes[4] ?? 0) + (bytes[5] ?? 0) * 256
        : undefined
