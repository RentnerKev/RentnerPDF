// `Engine.renderToStream`: the PDF as a `ReadableStream` of chunks. The PDF
// writer writes the whole document before it returns (D-11), so the render
// finishes before the first chunk. Each chunk is a copy with a buffer of its
// own: views of one buffer would break the rest of the stream once a reader
// transfers a chunk to a worker, and would send the whole PDF with each
// chunk that is cloned.
import { abortedError, subscribeAbort } from './abort.ts'
import type { PdfBytes } from './Types/render-result.types.ts'

/** Bytes per chunk: small enough for HTTP responses to start early. */
const CHUNK_BYTES = 64 * 1024

/**
 * Starts `render` at once and returns its PDF as a stream. `signal` and
 * cancelling the stream both cancel the render.
 */
export function pdfStream(
    render: (signal: AbortSignal) => Promise<PdfBytes>,
    signal: AbortSignal | undefined,
): ReadableStream<Uint8Array<ArrayBuffer>> {
    const controller = new AbortController()
    const finish =
        signal === undefined
            ? (): void => undefined
            : subscribeAbort(signal, () => controller.abort(signal.reason))
    const rendering = render(controller.signal)
    // Read by `pull`; a stream nobody reads must not leave an unhandled
    // rejection behind.
    rendering.catch(() => undefined)
    let offset = 0
    return new ReadableStream<Uint8Array<ArrayBuffer>>({
        async pull(stream) {
            let pdf: PdfBytes
            try {
                pdf = await rendering
            } catch (error) {
                finish()
                stream.error(error)
                return
            }
            if (controller.signal.aborted) {
                finish()
                stream.error(abortedError(controller.signal.reason))
                return
            }
            const end = Math.min(offset + CHUNK_BYTES, pdf.length)
            // Not `slice`: the native engine returns a Buffer, whose `slice`
            // is a view.
            stream.enqueue(new Uint8Array(pdf.subarray(offset, end)))
            offset = end
            if (offset >= pdf.length) {
                finish()
                stream.close()
            }
        },
        cancel(reason) {
            finish()
            controller.abort(reason)
        },
    })
}
