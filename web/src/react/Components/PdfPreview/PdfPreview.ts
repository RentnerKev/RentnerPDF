import { createElement, type ReactNode } from 'react'
import { onDemand } from '../../on-demand.ts'
import type {
    PdfLivePreviewProps,
    PdfPreviewProps,
} from './Types/live-preview.types.ts'

// What draws the pages comes on demand, so other parts of the page are there
// before it.
const LivePreview = /* @__PURE__ */ onDemand<PdfLivePreviewProps<unknown>>(
    async () => (await import('./Components/LivePreview.tsx')).LivePreview,
)
const DocumentPreview = /* @__PURE__ */ onDemand<PdfPreviewProps>(
    async () =>
        (await import('./Components/DocumentPreview.tsx')).DocumentPreview,
)

function logError(error: unknown): void {
    console.error(error)
}

/**
 * Shows a document while it is being edited. The pages are drawn on a canvas
 * and follow every keystroke. They keep their scroll position and zoom, and
 * their elements are clickable.
 *
 * With `document`, the page renders the document itself: React components of
 * this entry, elements of the own JSX runtime and documents of the factories.
 * Components run on the page, apart from its own tree, and a Web Worker does
 * the rest:
 *
 * ```tsx
 * <PdfPreview document={<Invoice draft={draft} />} toolbar />
 * ```
 *
 * With `input` and `render`, a server renders it. `render` is the URL of a
 * route that answers with `previewResponse()`, or a function that calls
 * `renderPreview`:
 *
 * ```tsx
 * <PdfPreview
 *     input={draft}
 *     render="/api/invoice-preview"
 *     onElementClick={({ id }) => focusField(id)}
 * />
 * ```
 *
 * Both forms show `fallback` until there are pages, and `error` instead once
 * a render has failed. After a later failure the previous pages stay.
 * `onError` gets every error; without it and without `error`, errors go to the
 * console. For the viewer of the browser instead of the pages, show the `url`
 * of `usePdf` in an `<iframe>`.
 *
 * @experimental Stable from v1.6.0 on, unless an incompatible change follows
 * after v1.5.0.
 */
export function PdfPreview<Input>(props: PdfLivePreviewProps<Input>): ReactNode
export function PdfPreview(props: PdfPreviewProps): ReactNode
export function PdfPreview(
    props: PdfPreviewProps | PdfLivePreviewProps<unknown>,
): ReactNode {
    const { fallback, error, onError } = props
    // A server shows the fallback and calls no hooks. Next.js loads packages
    // of `serverExternalPackages` with another React than the one it renders
    // with, and every hook would fail there.
    if (!('window' in globalThis)) return fallback
    // Nobody would see an error without a place to show it.
    const reported = {
        onError: onError ?? (error === undefined ? logError : undefined),
    }
    if ('render' in props)
        return createElement(LivePreview, { ...props, ...reported })
    return props.document === null || props.document === undefined
        ? fallback
        : createElement(DocumentPreview, { ...props, ...reported })
}
