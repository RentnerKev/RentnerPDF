// `renderToPdf`: React renders the document with `react-dom/static`, and the
// engine turns the markup into a PDF (see `render-element.ts`).
import type { ReactNode } from 'react'
import { arrayBufferBytes } from '../engine/array-buffer-bytes.ts'
import { internalsOf } from '../engine/markup.ts'
import { defaultEngine } from '../engine/render.ts'
import type {
    PdfBytes,
    RenderResult,
} from '../engine/Types/render-result.types.ts'
import {
    renderElementDetailed,
    renderElementMarkup,
    renderElementPreview,
    runDetailed,
    runMarkup,
    withElement,
} from './render-element.ts'
import { prerenderMarkup } from './static.ts'
import type {
    ElementRenderer,
    RenderedMarkup,
    RenderToPdfOptions,
    RenderToPreviewOptions,
} from './Types/render.types.ts'

/** Renders with `react-dom/static` and `engine`, or else the default one. */
function rendererOf({ engine }: RenderToPdfOptions): ElementRenderer {
    return {
        prerender: prerenderMarkup,
        open: async (signal) =>
            internalsOf(engine ?? (await defaultEngine(signal))),
    }
}

/** Renders a React element to `rpdf-*` markup; see `renderElementMarkup`. */
export function renderToMarkup(
    element: ReactNode,
    options: RenderToPdfOptions = {},
): Promise<RenderedMarkup> {
    return renderElementMarkup(element, { prerender: prerenderMarkup }, options)
}

/**
 * Renders a React element whose root renders a `Document` to PDF bytes.
 * Hooks, context, `use()` and Suspense work as in server rendering; the
 * engine renders off the event loop on the native backend. `signal` and
 * `timeoutMs` cancel the React render and the engine's work alike.
 *
 * ```tsx
 * const pdf = await renderToPdf(<Invoice invoice={loadInvoice(id)} />, {
 *     engine,
 *     timeoutMs: 10_000,
 * })
 * ```
 */
export async function renderToPdf(
    element: ReactNode,
    options: RenderToPdfOptions = {},
): Promise<PdfBytes> {
    return withElement(
        'renderToPdf()',
        element,
        options,
        rendererOf(options),
        async (engine, signal, rendered, settings) => {
            const listener = engine.report(options.onWarning)
            if (listener === undefined && settings.encryption === undefined) {
                const pdf = await runMarkup(
                    engine,
                    options,
                    signal,
                    rendered,
                    (progress) =>
                        engine.backend.renderMarkup(rendered, signal, progress),
                )
                return arrayBufferBytes(pdf)
            }
            const { pdf, warnings } = await runDetailed(
                engine,
                options,
                signal,
                rendered,
                settings,
            )
            listener?.(warnings)
            return pdf
        },
    )
}

/**
 * Renders like {@link renderToPdf} and also returns the page count, the
 * warnings and the wrap diagnostics.
 */
export function renderToPdfDetailed(
    element: ReactNode,
    options: RenderToPdfOptions = {},
): Promise<RenderResult> {
    return renderElementDetailed(element, options, rendererOf(options))
}

/**
 * Renders what `PdfPreview` shows while a document is edited, like
 * {@link renderToPdf}: the changed pages in a compact form the browser draws
 * on a canvas, or the PDF where it has to. Return the bytes from the route
 * that the component's `render` function calls.
 *
 * ```tsx
 * const preview = await renderToPreview(<Invoice {...draft} />, {
 *     engine,
 *     request,
 * })
 * return new Response(preview)
 * ```
 *
 * @experimental Stable from v1.6.0 on, unless an incompatible change follows
 * after v1.5.0.
 */
export function renderToPreview(
    element: ReactNode,
    options: RenderToPreviewOptions = {},
): Promise<PdfBytes> {
    return renderElementPreview(element, options, rendererOf(options))
}
