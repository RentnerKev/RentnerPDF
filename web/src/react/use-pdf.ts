// `usePdf`: a live PDF preview for React apps in the browser. Pair it with
// `createWorkerEngine()` from `@rentnerkev/pdf/worker`, so documents
// render in a Web Worker and typing never blocks the page.
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import type { RenderInput } from '../engine/Types/engine.ts'
import {
    debounceDelay,
    initialPdfState,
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
    const [renderState, setRenderState] = useState(() =>
        withStatus(statusFor(document))(initialPdfState),
    )
    const [objectUrl, setObjectUrl] = useState<{
        revision: symbol
        url: string
    }>()
    const latestEngine = useRef(engine)
    const engineValue = typeof engine === 'function' ? undefined : engine
    const missing = document === null || document === undefined
    // Adopting a changed document while rendering is React's pattern for
    // state derived from props; equal documents keep the old identity. The
    // status changes in the same render, so it never shows the previous
    // document's `done`.
    if (!sameDocument(current, document)) {
        setCurrent(document)
        setRenderState(missing ? initialPdfState : withStatus('rendering'))
    }

    // A callback can change on each parent render. Read the committed one
    // when the next PDF render starts, including after the debounce delay.
    useLayoutEffect(() => {
        latestEngine.current = engine
    }, [engine])

    useEffect(() => {
        if (current === null || current === undefined) return undefined
        return schedulePdfRender({
            document: current,
            engine:
                engineValue ??
                (() => {
                    const source = latestEngine.current
                    return typeof source === 'function' ? source() : source
                }),
            debounceMs: delay,
            update: (change) =>
                setRenderState((previous) =>
                    previous.status === 'idle' ? previous : change(previous),
                ),
        })
    }, [current, engineValue, delay])

    const { pdf, revision } = renderState
    useLayoutEffect(() => {
        if (pdf === undefined || revision === undefined) return undefined
        // Tie each URL to the committed PDF. Strict Mode or a revealed
        // Activity can run this again with the same PDF after cleanup.
        const url = URL.createObjectURL(
            new Blob([pdf], { type: 'application/pdf' }),
        )
        setObjectUrl({ revision, url })
        return () => {
            URL.revokeObjectURL(url)
            // A hidden Activity keeps its state when it disconnects effects.
            setObjectUrl((currentUrl) =>
                currentUrl?.url === url ? undefined : currentUrl,
            )
        }
    }, [pdf, revision])

    const state = useMemo(() => {
        const { revision: completed, ...snapshot } = renderState
        if (objectUrl !== undefined && objectUrl.revision === completed) {
            return { ...snapshot, url: objectUrl.url }
        }
        return snapshot.status === 'done'
            ? withStatus('rendering')(snapshot)
            : snapshot
    }, [objectUrl, renderState])

    return { state }
}
