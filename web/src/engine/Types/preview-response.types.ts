import type { RenderInput } from './engine.types.ts'
import type { PdfRequestOptions } from './pdf-response.types.ts'

/**
 * What `previewResponse()` reads of a request. Its body is the JSON that
 * `<PdfPreview render="/api/…">` posts.
 */
export type PreviewHttpRequest = Pick<Request, 'body' | 'headers' | 'signal'>

/**
 * The document for the `input` of a `PdfPreview`, or the `Response` to answer
 * with instead. The input comes from the browser, so check it first.
 */
export type PreviewDocument<Document = RenderInput> = (
    input: unknown,
) => Document | Response | Promise<Document | Response>

/** Options of `previewResponse()`. */
export interface PreviewResponseOptions extends Pick<
    PdfRequestOptions,
    'engine' | 'timeoutMs'
> {
    /**
     * More headers, for example for a route on another origin. They win over
     * the own ones, such as `cache-control: no-store`.
     */
    readonly headers?: PdfRequestOptions['headers']
}

/** What the browser posts to the route of a preview. */
export interface PreviewBody {
    readonly input: unknown
    readonly request: string
}
