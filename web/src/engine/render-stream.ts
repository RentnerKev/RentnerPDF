// `Engine.renderToStream`: the PDF as a `ReadableStream` of chunks. krilla
// writes the whole document before it returns (D-11), so the render
// finishes before the first chunk; the stream hands out the finished bytes
// in chunks without copying them. Writing pages into the stream while they
// are rendered is planned after 1.0.
import { abortedError } from './abort.ts'
import type { PdfBytes } from './Types/render-result.ts'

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
    const onAbort = (): void => controller.abort(signal?.reason)
    if (signal?.aborted === true) controller.abort(signal.reason)
    else signal?.addEventListener('abort', onAbort, { once: true })
    const finish = (): void => signal?.removeEventListener('abort', onAbort)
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
            stream.enqueue(pdf.subarray(offset, end))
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
