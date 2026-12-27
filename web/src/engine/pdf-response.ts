// `pdfResponse`: PDFs as web `Response`s, which the route handlers of
// TanStack Start, Next.js, Hono, Bun and Workers return.
import { checkTimeout, deadline } from './abort.ts'
import { arrayBufferBytes } from './array-buffer-bytes.ts'
import { safeFileName, shortFileName } from './file-name.ts'
import { getDefaultEngine } from './render.ts'
import type { RenderInput } from './Types/engine.types.ts'
import type {
    PdfRequestOptions,
    PdfResponseBody,
    PdfResponseOptions,
} from './Types/pdf-response.types.ts'
import type { PdfBytes } from './Types/render-result.types.ts'

/** What servers log for a client that left before the answer; nobody reads it. */
const CLIENT_CLOSED_REQUEST = 499

/** Whether `pdfResponse()` got a request, and not a finished PDF. */
export function isRequest(
    source: PdfResponseBody | Pick<Request, 'signal'>,
): source is Pick<Request, 'signal'> {
    return isObject(source) && 'signal' in source
}

function isObject(value: unknown): value is object {
    return typeof value === 'object' && value !== null
}

/** `inline` or `attachment` with the name of the file (RFC 6266). */
function contentDisposition({
    filename = '',
    download = false,
}: PdfResponseOptions): string {
    const type = download ? 'attachment' : 'inline'
    const name = shortFileName(safeFileName(filename))
    if (name === '') return type
    // A header holds ASCII only. `filename*` has the whole name, `filename`
    // is for clients that do not know it.
    const ascii = name.replace(/[^\x20-\x7e]|%/gu, '_')
    if (ascii === name) return `${type}; filename="${name}"`
    const encoded = encodeURIComponent(name).replace(
        /['()*]/g,
        (character) => `%${character.charCodeAt(0).toString(16).toUpperCase()}`,
    )
    return `${type}; filename="${ascii}"; filename*=UTF-8''${encoded}`
}

/** The response with a finished PDF. */
export function finishedPdfResponse(
    pdf: PdfResponseBody,
    options: PdfResponseOptions = {},
): Response {
    // Without the check, a forgotten `await` sends "[object Promise]".
    if (!isObject(pdf) || !('byteLength' in pdf || 'getReader' in pdf))
        throw new TypeError(
            'pdfResponse() takes a PDF (its bytes or a stream), or a Request and the document to render',
        )
    const body = pdf instanceof Uint8Array ? arrayBufferBytes(pdf) : pdf
    const headers = new Headers(options.headers)
    if (!headers.has('content-type'))
        headers.set('content-type', 'application/pdf')
    if (!headers.has('content-disposition'))
        headers.set('content-disposition', contentDisposition(options))
    return new Response(body, { headers })
}

/**
 * The response to `request` with the PDF of `render`, which stops with the
 * request's signal: a client that left is no error of the server.
 */
export async function renderedPdfResponse(
    { signal }: Pick<Request, 'signal'>,
    options: PdfRequestOptions | undefined,
    render: (signal: AbortSignal) => Promise<PdfBytes>,
): Promise<Response> {
    let pdf: PdfBytes
    try {
        pdf = await render(signal)
    } catch (error) {
        if (!signal.aborted) throw error
        return new Response(null, { status: CLIENT_CLOSED_REQUEST })
    }
    return finishedPdfResponse(pdf, options)
}

async function renderWithin(
    input: RenderInput,
    { engine, timeoutMs }: PdfRequestOptions = {},
    signal: AbortSignal,
): Promise<PdfBytes> {
    checkTimeout(timeoutMs)
    const limit = deadline(signal, timeoutMs)
    try {
        return await (engine ?? (await getDefaultEngine())).render(input, {
            signal: limit?.signal ?? signal,
        })
    } finally {
        limit?.clear()
    }
}

/**
 * The web `Response` with a PDF: its content type, and shown in the browser
 * under `filename`, or saved as a file with `download`. Takes the bytes or
 * the stream of a finished PDF, or a request and the document to render.
 *
 * ```tsx
 * return pdfResponse(request, <Invoice invoice={invoice} />, {
 *     filename: `${invoice.number}.pdf`,
 * })
 * ```
 *
 * With a request, the render stops when the client leaves; a failed render
 * rejects, so the framework answers it with its error page.
 */
export function pdfResponse(
    pdf: PdfResponseBody,
    options?: PdfResponseOptions,
): Response
export function pdfResponse(
    request: Pick<Request, 'signal'>,
    document: RenderInput,
    options?: PdfRequestOptions,
): Promise<Response>
export function pdfResponse(
    source: PdfResponseBody | Pick<Request, 'signal'>,
    second?: RenderInput | PdfResponseOptions,
    options?: PdfRequestOptions,
): Response | Promise<Response> {
    return isRequest(source)
        ? renderedPdfResponse(source, options, (signal) =>
              renderWithin(second as RenderInput, options, signal),
          )
        : finishedPdfResponse(source, second as PdfResponseOptions)
}
