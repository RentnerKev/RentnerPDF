import type { RenderInput } from './engine.types.ts'
import type { PdfRequestOptions } from './pdf-response.types.ts'
import type { StandardSchema } from './standard-schema.types.ts'

/**
 * What `previewResponse()` reads of a request. Its body is the JSON that
 * `<PdfPreview render="/api/…">` posts.
 */
export type PreviewHttpRequest = Pick<Request, 'body' | 'headers' | 'signal'>

/**
 * The document for the `input` of a `PdfPreview`, or the `Response` to answer
 * with instead. The input comes from the browser: check it first, or pass a
 * `schema`, which gives it its type.
 */
export type PreviewDocument<Document = RenderInput, Input = unknown> = (
    input: Input,
) => Document | Response | Promise<Document | Response>

/** Options of `previewResponse()`. */
export interface PreviewResponseOptions<
    Schema extends StandardSchema | undefined = StandardSchema | undefined,
> extends Pick<PdfRequestOptions, 'engine' | 'timeoutMs'> {
    /**
     * Checks the input before the document gets it: a schema of Zod, Valibot,
     * ArkType or another library with Standard Schema. The document gets the
     * value that the schema returns. Input that does not match is answered
     * with status 400 and the names of the fields.
     */
    readonly schema?: Schema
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
