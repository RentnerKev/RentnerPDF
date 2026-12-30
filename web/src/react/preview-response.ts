import type { ReactNode } from 'react'
import { renderWithin } from '../engine/pdf-response.ts'
import { respondWithPreview } from '../engine/preview-response.ts'
import type {
    PreviewDocument,
    PreviewHttpRequest,
    PreviewResponseOptions,
} from '../engine/Types/preview-response.types.ts'
import { renderToPreview } from './render.ts'

/**
 * Answers the route that `<PdfPreview render="/api/…">` calls, like
 * `previewResponse()` of `@rentnerkev/pdf`: `document` gets the `input` of the
 * preview and returns the React element to render with `renderToPreview()`.
 * The input comes from the browser, so check it first; a `Response` that
 * `document` returns is the answer.
 *
 * ```tsx
 * return previewResponse(request, (input) => {
 *     const draft = invoiceDraft.safeParse(input)
 *     if (!draft.success) return new Response('Invalid invoice', { status: 400 })
 *     return <Invoice {...draft.data} />
 * })
 * ```
 *
 * The answer has the header `cache-control: no-store`. A body that is no
 * request of a preview gets status 400, one above 4 MiB gets 413. The render
 * stops when the browser no longer needs it; a failed render rejects, so the
 * framework answers it with its error page.
 *
 * @experimental Exempt from SemVer in 1.x until promoted, like `PdfPreview`.
 */
export function previewResponse(
    request: PreviewHttpRequest,
    document: PreviewDocument<ReactNode>,
    options: PreviewResponseOptions = {},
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
