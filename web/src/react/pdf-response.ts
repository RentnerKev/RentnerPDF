import type { ReactNode } from 'react'
import {
    finishedPdfResponse,
    isRequest,
    responseWith,
    respondTo,
} from '../engine/pdf-response.ts'
import type {
    PdfRequestOptions,
    PdfResponseBody,
    PdfResponseOptions,
} from '../engine/Types/pdf-response.types.ts'
import { renderToPdf } from './render.ts'
import type { RenderToPdfOptions } from './Types/render.types.ts'

/** Those of `options` that `renderToPdf()` and `renderToPreview()` take. */
export function renderOptions({
    engine,
    timeoutMs,
}: Pick<PdfRequestOptions, 'engine' | 'timeoutMs'>): Pick<
    RenderToPdfOptions,
    'engine' | 'timeoutMs'
> {
    return {
        ...(engine && { engine }),
        ...(timeoutMs === undefined ? {} : { timeoutMs }),
    }
}

/**
 * The web `Response` with a PDF, like `pdfResponse()` of `@rentnerkev/pdf`:
 * takes the bytes or the stream of a finished PDF, or a request and the
 * React element to render with `renderToPdf()`.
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
    document: ReactNode,
    options?: PdfRequestOptions,
): Promise<Response>
export function pdfResponse(
    source: PdfResponseBody | Pick<Request, 'signal'>,
    second?: ReactNode | PdfResponseOptions,
    options: PdfRequestOptions = {},
): Response | Promise<Response> {
    if (!isRequest(source))
        return finishedPdfResponse(source, second as PdfResponseOptions)
    return respondTo(source, async (signal) =>
        responseWith(
            await renderToPdf(second as ReactNode, {
                ...renderOptions(options),
                encryption: options.encryption,
                signal,
            }),
            options,
        ),
    )
}
