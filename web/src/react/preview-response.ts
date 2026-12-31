import type { ReactNode } from 'react'
import { renderWithin } from '../engine/pdf-response.ts'
import { respondWithPreview } from '../engine/preview-response.ts'
import type {
    PreviewDocument,
    PreviewHttpRequest,
    PreviewResponseOptions,
} from '../engine/Types/preview-response.types.ts'
import type {
    SchemaOutput,
    StandardSchema,
} from '../engine/Types/standard-schema.types.ts'
import { renderToPreview } from './render.ts'

/**
 * Answers the route that `<PdfPreview render="/api/…">` calls, like
 * `previewResponse()` of `@rentnerkev/pdf`: `document` gets the `input` of the
 * preview and returns the React element to render with `renderToPreview()`.
 * The input comes from the browser, so pass a `schema` that checks it, or check
 * it yourself; a `Response` that `document` returns is the answer.
 *
 * ```tsx
 * return previewResponse(request, (draft) => <Invoice {...draft} />, {
 *     schema: invoiceDraft,
 * })
 * ```
 *
 * The answer has the header `cache-control: no-store`. A body that is no
 * request of a preview and input that does not match the `schema` get status
 * 400, a body above 4 MiB gets 413. The render stops when the browser no
 * longer needs it; a failed render rejects, so the framework answers it with
 * its error page.
 *
 * @experimental Stable from v1.6.0 on, unless an incompatible change follows
 * after v1.5.0.
 */
export function previewResponse<
    Schema extends StandardSchema | undefined = undefined,
>(
    request: PreviewHttpRequest,
    document: PreviewDocument<ReactNode, SchemaOutput<Schema>>,
    options: PreviewResponseOptions<Schema> = {},
): Promise<Response> {
    return respondWithPreview(
        request,
        document,
        options,
        (element, { request: pages, signal: client }) =>
            renderWithin(
                'previewResponse()',
                options,
                client,
                (engine, signal) =>
                    renderToPreview(element, {
                        engine,
                        signal,
                        request: pages,
                    }),
            ),
    )
}
