// `usePdf`: a live PDF preview for React apps in the browser. Pair it with
// `createWorkerEngine()` from `@rentnerkev/pdf`, so documents render in a
// Web Worker and typing never blocks the page.
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import type { RenderInput } from '../../engine/Types/engine.types.ts'
import {
    debounceDelay,
    initialPdfState,
    schedulePdfRender,
    startRendering,
    withStatus,
} from '../pdf-render.ts'
import { sameDocument } from '../same-document.ts'
import type {
    PdfRendererSource,
    PdfStatus,
    UsePdfOptions,
    UsePdfResult,
} from '../Types/preview.types.ts'

/** The status while `document` waits for its render, or has none. */
function statusFor(document: RenderInput | null | undefined): PdfStatus {
    return document === null || document === undefined ? 'idle' : 'rendering'
}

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
    const ownedUrls = useRef(new Set<string>())
    const completedRequest = useRef<{
        document: RenderInput
        engine: PdfRendererSource | undefined
        delay: number
    }>(undefined)
    const latestEngine = useRef(engine)
    const engineValue = typeof engine === 'function' ? undefined : engine
    const missing = document === null || document === undefined
    // Adopting a changed document while rendering is React's pattern for
    // state derived from props; equal documents keep the old identity. The
    // status changes in the same render, so it never shows the previous
    // document's `done`.
    if (!sameDocument(current, document)) {
        setCurrent(document)
        setRenderState(missing ? initialPdfState : startRendering)
    }

    // A callback can change on each parent render. Read the committed one
    // when the next PDF render starts, including after the debounce delay.
    useLayoutEffect(() => {
        latestEngine.current = engine
    }, [engine])

    useEffect(() => {
        // Hidden Activities disconnect effects while retaining the last result.
        const last = completedRequest.current
        if (
            last !== undefined &&
            last.document === current &&
            last.engine === engineValue &&
            last.delay === delay
        ) {
            return undefined
        }
        completedRequest.current = undefined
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
            onRendered: () => {
                completedRequest.current = {
                    document: current,
                    engine: engineValue,
                    delay,
                }
            },
            update: (change) =>
                setRenderState((previous) =>
                    previous.status === 'idle' ? previous : change(previous),
                ),
        })
    }, [current, engineValue, delay])

    useLayoutEffect(() => {
        const urls = ownedUrls.current
        return () => {
            for (const url of urls) URL.revokeObjectURL(url)
            urls.clear()
            // A hidden Activity retains state after its URLs have been revoked.
            setObjectUrl(undefined)
        }
    }, [])

    const { pdf, revision } = renderState
    useLayoutEffect(() => {
        if (pdf === undefined || revision === undefined) {
            setObjectUrl(undefined)
            return
        }
        const url = URL.createObjectURL(
            new Blob([pdf], { type: 'application/pdf' }),
        )
        ownedUrls.current.add(url)
        setObjectUrl({ revision, url })
    }, [pdf, revision])

    useLayoutEffect(() => {
        // The iframe can keep using the old URL until its replacement commits.
        if (objectUrl?.revision !== revision) return
        const urls = ownedUrls.current
        for (const url of urls) {
            if (url !== objectUrl?.url) {
                URL.revokeObjectURL(url)
                urls.delete(url)
            }
        }
    }, [objectUrl, revision])

    const state = useMemo(() => {
        const { revision: completed, ...snapshot } = renderState
        const visible =
            snapshot.status === 'done' && objectUrl?.revision !== completed
                ? withStatus('rendering')(snapshot)
                : snapshot
        return visible.status === 'idle' || objectUrl === undefined
            ? visible
            : { ...visible, url: objectUrl.url }
    }, [objectUrl, renderState])

    return { state }
}
