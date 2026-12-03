// `usePdf`: a live PDF preview for React apps in the browser. Pair it with
// `createWorkerEngine()` from `@rentnerkev/pdf/worker`, so documents
// render in a Web Worker and typing never blocks the page.
import { useEffect, useRef, useState } from 'react'
import type { RenderInput } from '../engine/Types/engine.ts'
import {
    debounceDelay,
    initialPdfState,
    releasePdfUrls,
    schedulePdfRender,
    withStatus,
} from './pdf-render.ts'
import { sameDocument } from './same-document.ts'
import type { PdfStatus, UsePdfOptions, UsePdfResult } from './Types/preview.ts'

/** The status while `document` waits for its render, or has none. */
const statusFor = (document: RenderInput | null | undefined): PdfStatus =>
    document === null || document === undefined ? 'idle' : 'rendering'

/**
 * Renders `document` (an element of the own JSX runtime or an IR document)
 * and keeps the latest PDF, its object URL, warnings and errors. A new
 * render starts when the document changes in content (a new element with
 * the same props does not count) and has stayed unchanged for
 * `debounceMs`; a newer document cancels the render in progress. A missing
 * document clears the preview. Components are evaluated on the page. A
 * worker engine renders the IR in a worker.
 *
 * ```tsx
 * const engine = () => (pdfEngine ??= createWorkerEngine({ worker: … }))
 *
 * function InvoicePreview({ invoice }: { invoice: InvoiceData }) {
 *     const { state } = usePdf(<Invoice invoice={invoice} />, { engine })
 *     return state.url && <iframe src={state.url} title="Invoice" />
 * }
 * ```
 *
 * @experimental Exempt from SemVer in 1.x until promoted: its options and
 * state may change in a minor release.
 */
export function usePdf(
    document: RenderInput | null | undefined,
    { engine, debounceMs }: UsePdfOptions,
): UsePdfResult {
    const delay = debounceDelay(debounceMs)
    const [current, setCurrent] = useState(document)
    const [state, setState] = useState(() =>
        withStatus(statusFor(document))(initialPdfState),
    )
    const urls = useRef<Set<string>>(new Set())
    const missing = document === null || document === undefined
    // Adopting a changed document while rendering is React's pattern for
    // state derived from props; equal documents keep the old identity. The
    // status changes in the same render, so it never shows the previous
    // document's `done`.
    if (!sameDocument(current, document)) {
        setCurrent(document)
        setState(missing ? initialPdfState : withStatus('rendering'))
    }

    useEffect(() => {
        if (current === null || current === undefined) return undefined
        return schedulePdfRender({
            document: current,
            engine,
            debounceMs: delay,
            update: (change) =>
                setState((previous) =>
                    previous.status === 'idle' ? previous : change(previous),
                ),
            onUrlCreated: (url) => {
                urls.current.add(url)
            },
        })
    }, [current, engine, delay])

    const { url } = state
    useEffect(() => {
        // A batched update can clear the document before a URL reaches the UI.
        if (missing || url !== undefined) {
            releasePdfUrls(urls.current, missing ? undefined : url)
        }
    }, [missing, url])

    useEffect(() => {
        const ownedUrls = urls.current
        return () => releasePdfUrls(ownedUrls)
    }, [])

    return { state }
}
