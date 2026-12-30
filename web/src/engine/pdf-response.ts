// `pdfResponse`: PDFs as web `Response`s, which the route handlers of
// TanStack Start, Next.js, Hono, Bun and Workers return.
import { checkTimeout, deadline } from './abort.ts'
import { arrayBufferBytes } from './array-buffer-bytes.ts'
import { safeFileName, shortFileName } from './file-name.ts'
import { reportWarnings } from './markup.ts'
import { optionWarnings } from './option-names.ts'
import { defaultEngine } from './render.ts'
import type { Engine, RenderInput } from './Types/engine.types.ts'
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

/** The response with a PDF as it is. */
export function responseWith(
    pdf: PdfResponseBody,
    options: PdfResponseOptions,
): Response {
    // Without the check, a forgotten `await` sends "[object Promise]".
    if (!isObject(pdf) || !('byteLength' in pdf || 'getReader' in pdf))
        throw new TypeError(
            'pdfResponse() takes a PDF (its bytes or a stream), or a Request and the document to render',
        )
    const body = pdf instanceof Uint8Array ? arrayBufferBytes(pdf) : pdf
    return new Response(body, {
        headers: withDefaults(options.headers, {
            'content-type': 'application/pdf',
            'content-disposition': contentDisposition(options),
        }),
    })
}

/** The response with a PDF that the application already has. */
export function finishedPdfResponse(
    pdf: PdfResponseBody,
    options: PdfResponseOptions & Pick<PdfRequestOptions, 'encryption'> = {},
): Response {
    // Without the check, a PDF would be sent without its password.
    if (options.encryption !== undefined)
        throw new TypeError(
            'pdfResponse() cannot encrypt a finished PDF: pass `encryption` to the function that renders it, or to mergePdfs()',
        )
    reportWarnings(undefined, optionWarnings('pdfResponse(pdf)', options))
    return responseWith(pdf, options)
}

/** An application's headers, and the `defaults` that it does not set. */
export function withDefaults(
    own: PdfResponseOptions['headers'],
    defaults: Readonly<Record<string, string>>,
): Headers {
    const headers = new Headers(own)
    for (const [name, value] of Object.entries(defaults))
        if (!headers.has(name)) headers.set(name, value)
    return headers
}

/**
 * The response of `respond`, which stops with the request's `signal`: a
 * client that left is no error of the server.
 */
export async function respondTo(
    { signal }: Pick<Request, 'signal'>,
    respond: (signal: AbortSignal) => Promise<Response>,
): Promise<Response> {
    try {
        return await respond(signal)
    } catch (error) {
        if (!signal.aborted) throw error
        return new Response(null, { status: CLIENT_CLOSED_REQUEST })
    }
}

/**
 * Renders with the engine of `options`, or the default one, in their time.
 * `responder` is the function that got them.
 */
export async function renderWithin(
    responder: 'pdfResponse()' | 'previewResponse()',
    options: Pick<PdfRequestOptions, 'engine' | 'timeoutMs'>,
    signal: AbortSignal,
    render: (engine: Engine, signal: AbortSignal) => Promise<PdfBytes>,
): Promise<PdfBytes> {
    const unknown = optionWarnings(responder, options)
    const { timeoutMs } = options
    checkTimeout(timeoutMs)
    const limit = deadline(signal, timeoutMs)
    const ends = limit?.signal ?? signal
    try {
        const engine = options.engine ?? (await defaultEngine(ends))
        reportWarnings(engine, unknown)
        return await render(engine, ends)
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
    options: PdfRequestOptions = {},
): Response | Promise<Response> {
    if (!isRequest(source))
        return finishedPdfResponse(source, second as PdfResponseOptions)
    return respondTo(source, async (client) =>
        responseWith(
            await renderWithin(
                'pdfResponse()',
                options,
                client,
                (engine, signal) =>
                    engine.render(second as RenderInput, {
                        signal,
                        encryption: options.encryption,
                    }),
            ),
            options,
        ),
    )
}
