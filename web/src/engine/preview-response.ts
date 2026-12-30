// `previewResponse`: the route that `<PdfPreview render="/api/…">` calls, as
// a web `Response` like that of `pdfResponse()`.
import { raceAbort, subscribeAbort } from './abort.ts'
import { concatBytes } from './bytes.ts'
import { RentnerPdfError } from './errors.ts'
import { renderWithin, respondTo, withDefaults } from './pdf-response.ts'
import { assertSchema, checkInput } from './schema-input.ts'
import type { RenderInput } from './Types/engine.types.ts'
import type {
    PreviewBody,
    PreviewDocument,
    PreviewHttpRequest,
    PreviewResponseOptions,
} from './Types/preview-response.types.ts'
import type { PdfBytes } from './Types/render-result.types.ts'
import type {
    SchemaOutput,
    StandardSchema,
} from './Types/standard-schema.types.ts'

/** Room for long documents and a few pictures as `data:` URLs. */
const MAX_BODY_MIB = 4
const MAX_BODY_BYTES = MAX_BODY_MIB * 1024 * 1024

/** The whole body, or `undefined` for one above the limit. */
async function readBody(
    { body, headers }: PreviewHttpRequest,
    signal: AbortSignal,
): Promise<Uint8Array | undefined> {
    if (Number(headers.get('content-length')) > MAX_BODY_BYTES) return undefined
    const chunks: Uint8Array[] = []
    if (body === null) return concatBytes(chunks)
    const reader = body.getReader()
    function stop(): void {
        // The answer does not wait for the rest of the body.
        void reader.cancel().catch(() => undefined)
    }
    const unsubscribe = subscribeAbort(signal, stop)
    try {
        let length = 0
        for (;;) {
            // eslint-disable-next-line no-await-in-loop -- The limit can stop the next read.
            const { done, value } = await reader.read()
            if (done) return concatBytes(chunks, length)
            length += value.byteLength
            if (length > MAX_BODY_BYTES) {
                stop()
                return undefined
            }
            chunks.push(value)
        }
    } finally {
        unsubscribe()
    }
}

/** `undefined` for anything that no `PdfPreview` sends. */
function parseBody(bytes: Uint8Array): PreviewBody | undefined {
    let body: unknown
    try {
        body = JSON.parse(
            new TextDecoder(undefined, { fatal: true }).decode(bytes),
        )
    } catch {
        return undefined
    }
    return isPreviewBody(body) ? body : undefined
}

function isPreviewBody(body: unknown): body is PreviewBody {
    return (
        typeof body === 'object' &&
        body !== null &&
        'input' in body &&
        'request' in body &&
        typeof body.request === 'string'
    )
}

/** Whether the engine could not read what the preview asks for. */
function isMalformedRequest(error: unknown): boolean {
    return (
        error instanceof RentnerPdfError &&
        error.message.includes('malformed preview request')
    )
}

/**
 * The answer to `request`: the preview that `render` makes of the document
 * for its input. A refusal does not repeat the body, which can hold personal
 * data.
 */
export function respondWithPreview<
    Document,
    Schema extends StandardSchema | undefined,
>(
    request: PreviewHttpRequest,
    document: PreviewDocument<Document, SchemaOutput<Schema>>,
    { headers, schema }: PreviewResponseOptions<Schema>,
    render: (
        document: Document,
        options: { readonly request: string; readonly signal: AbortSignal },
    ) => Promise<PdfBytes>,
): Promise<Response> {
    function answer(
        status: number,
        body: PdfBytes | string,
        type: string,
    ): Response {
        return new Response(body, {
            status,
            headers: withDefaults(headers, {
                // An input can hold personal data, so no cache keeps its pages.
                'cache-control': 'no-store',
                'content-type': type,
            }),
        })
    }
    function refuse(status: number, reason: string): Response {
        return answer(status, reason, 'text/plain; charset=utf-8')
    }
    function refuseBody(): Response {
        return refuse(
            400,
            'The body is not a request of <PdfPreview>: previewResponse() needs the JSON object { input, request }',
        )
    }

    async function makeDocument(posted: unknown): Promise<Document | Response> {
        // Without a schema, the output is `unknown`, too.
        if (schema === undefined)
            return document(posted as SchemaOutput<Schema>)
        const input = await checkInput(schema, posted)
        return 'wrong' in input
            ? refuse(
                  400,
                  `The input does not match the schema of previewResponse(): ${input.wrong}`,
              )
            : document(input.value)
    }

    return respondTo(request, async (signal) => {
        if (schema !== undefined) assertSchema(schema, 'previewResponse()')
        const bytes = await raceAbort(readBody(request, signal), signal)
        if (bytes === undefined)
            return refuse(
                413,
                `The body is larger than the ${MAX_BODY_MIB} MiB that previewResponse() reads`,
            )
        const body = parseBody(bytes)
        if (body === undefined) return refuseBody()
        const input = await raceAbort(makeDocument(body.input), signal)
        if (input instanceof Response) return input
        try {
            const preview = await render(input, {
                request: body.request,
                signal,
            })
            return answer(200, preview, 'application/octet-stream')
        } catch (error) {
            if (!isMalformedRequest(error)) throw error
            return refuseBody()
        }
    })
}

/**
 * Answers the route that `<PdfPreview render="/api/…">` calls. `document` gets
 * the `input` of the preview and returns the document to render. The input
 * comes from the browser, so pass a `schema` that checks it, or check it
 * yourself; a `Response` that `document` returns is the answer.
 *
 * ```tsx
 * return previewResponse(request, (draft) => <Invoice {...draft} />, {
 *     schema: invoiceDraft,
 * })
 * ```
 *
 * The answer has the header `cache-control: no-store`, unless `headers` or
 * your own `Response` say something else. A body that is no request of a
 * preview and input that does not match the `schema` get status 400, a body
 * above 4 MiB gets 413. The render stops when the browser no longer needs it;
 * a failed render rejects, so the framework answers it with its error page.
 *
 * @experimental Stable from v1.6.0 on, unless an incompatible change follows
 * after v1.5.0.
 */
export function previewResponse<
    Schema extends StandardSchema | undefined = undefined,
>(
    request: PreviewHttpRequest,
    document: PreviewDocument<RenderInput, SchemaOutput<Schema>>,
    options: PreviewResponseOptions<Schema> = {},
): Promise<Response> {
    return respondWithPreview(
        request,
        document,
        options,
        (input, { request: pages, signal: client }) =>
            renderWithin(
                'previewResponse()',
                options,
                client,
                (engine, signal) =>
                    engine.renderPreview(input, { request: pages, signal }),
            ),
    )
}
