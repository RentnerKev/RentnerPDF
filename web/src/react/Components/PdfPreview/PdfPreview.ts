import { createElement, type ReactNode } from 'react'
import { onDemand } from '../../on-demand.ts'
import { placeholder } from '../../placeholder.ts'
import type { PdfLivePreviewProps } from './Types/live-preview.types.ts'
import type { PdfPreviewProps } from '../../Types/preview.types.ts'
import { usePdf } from '../../Hooks/usePdf.ts'

// The canvas preview comes on demand, so a page with the browser's viewer
// stays small.
const LivePreview = /* @__PURE__ */ onDemand<PdfLivePreviewProps<unknown>>(
    async () => (await import('./Components/LivePreview.tsx')).LivePreview,
)

/**
 * Shows a document while it is being edited.
 *
 * With `input` and `render`, the pages are drawn on a canvas and follow every
 * keystroke. They keep their scroll position and zoom, and their elements are
 * clickable. `render` is the URL of a route that answers with
 * `previewResponse()`, or a function that calls `renderPreview`, for example
 * in a worker:
 *
 * ```tsx
 * <PdfPreview
 *     input={draft}
 *     render="/api/invoice-preview"
 *     onElementClick={({ id }) => focusField(id)}
 * />
 * ```
 *
 * With `document`, the PDF is shown in the browser's own viewer:
 * `usePdf` and an `<iframe>` of its object URL. The previous PDF stays visible
 * while a newer document renders; each PDF gets a fresh frame, so the frame's
 * history stays empty. A missing document shows the fallback. Other props go
 * to the `<iframe>`.
 *
 * Both forms show `fallback` until there are pages, and `error` instead once
 * a render has failed. After a later failure the previous pages stay.
 * `onError` gets every error.
 *
 * ```tsx
 * <PdfPreview document={<Invoice invoice={invoice} />} className="h-full w-full" />
 * ```
 *
 * @experimental Exempt from SemVer in 1.x until promoted, like `usePdf`.
 */
export function PdfPreview<Input>(props: PdfLivePreviewProps<Input>): ReactNode
export function PdfPreview(props: PdfPreviewProps): ReactNode
export function PdfPreview(
    props: PdfPreviewProps | PdfLivePreviewProps<unknown>,
): ReactNode {
    // A server shows the fallback and calls no hooks. Next.js loads packages
    // of `serverExternalPackages` with another React than the one it renders
    // with, and every hook would fail there.
    if (!('window' in globalThis)) return props.fallback
    return 'render' in props
        ? createElement(LivePreview, props)
        : createElement(PdfFilePreview, props)
}

function PdfFilePreview({
    document,
    engine,
    debounceMs,
    onError,
    fallback,
    error,
    title = 'PDF preview',
    ...frame
}: PdfPreviewProps): ReactNode {
    const { state } = usePdf(document, { engine, debounceMs, onError })

    return state.url === undefined
        ? placeholder({ fallback, error }, state)
        : createElement('iframe', {
              ...frame,
              key: state.url,
              src: state.url,
              title,
          })
}
