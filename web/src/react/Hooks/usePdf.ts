// `usePdf`: a live PDF preview for React apps in the browser. Documents
// render in a Web Worker, so typing never blocks the page.
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import {
    debounceDelay,
    initialPdfState,
    schedulePdfRender,
    startRendering,
    withStatus,
} from '../pdf-render.ts'
import { sameDocument } from '../same-document.ts'
import type {
    PdfDocumentInput,
    PdfRendererSource,
    UsePdfOptions,
    UsePdfResult,
} from '../Types/preview.types.ts'
import { useLatest } from './useLatest.ts'

/** React itself gives up after 25, with an error that names no cause. */
const MAX_NEW_DOCUMENTS = 10

/**
 * Renders `document` (React components of this entry, an element of the own
 * JSX runtime or a document of the factories) and keeps the latest PDF, its
 * object URL, warnings and errors. A new render starts when the document
 * changes in content (a new element with the same props does not count) and
 * has stayed unchanged for `debounceMs`; a newer document cancels the render
 * in progress. A missing document clears the preview.
 *
 * Components run on the page, apart from its own tree, so pass what they need
 * as props. Functions, maps and objects of a class compare by identity: define
 * them outside of your component or with `useCallback()` and `useMemo()`. A Web
 * Worker renders the PDF. All documents of the page share its engine, which
 * `configurePdf()` gives your fonts, theme and limits.
 *
 * ```tsx
 * function InvoicePreview({ invoice }: { invoice: InvoiceData }) {
 *     const { state } = usePdf(<Invoice invoice={invoice} />)
 *     return state.url && <iframe src={state.url} title="Invoice" />
 * }
 * ```
 *
 * @experimental Exempt from SemVer in 1.x until promoted: its options and
 * state may change in a minor release.
 */
export function usePdf(
    document: PdfDocumentInput | null | undefined,
    { engine, debounceMs, onError }: UsePdfOptions = {},
): UsePdfResult {
    const delay = debounceDelay(debounceMs)
    const [current, setCurrent] = useState(document)
    const missing = document === null || document === undefined
    const [renderState, setRenderState] = useState(() =>
        withStatus(missing ? 'idle' : 'rendering')(initialPdfState),
    )
    const [objectUrl, setObjectUrl] = useState<{
        revision: symbol
        url: string
    }>()
    const ownedUrls = useRef(new Set<string>())
    const completedRequest = useRef<{
        document: PdfDocumentInput
        engine: PdfRendererSource | true | undefined
        delay: number
    }>(undefined)
    // A callback can change on each parent render, so all callbacks count as
    // the same engine (`true`), and only another engine starts a new PDF
    // render. Each one reads the committed engine when it starts, including
    // after the debounce delay.
    const latest = useLatest({ engine, onError })
    /** The last document adopted in the render that React has not finished. */
    const adopted = useRef<{ document: typeof document; count: number }>(
        undefined,
    )
    const engineValue = typeof engine === 'function' || engine
    // Adopting a changed document while rendering is React's pattern for
    // state derived from props; equal documents keep the old identity. The
    // status changes in the same render, so it never shows the previous
    // document's `done`.
    if (!sameDocument(current, document)) {
        // The same render again, and its document is another one already.
        const last = adopted.current
        const count =
            last !== undefined && last.document === current ? last.count + 1 : 1
        if (count > MAX_NEW_DOCUMENTS)
            throw new Error(
                'usePdf() gets another document with every render: a function, Map or class instance in its props is new each time. Define it outside of your component or with useCallback() or useMemo()',
            )
        adopted.current = { document, count }
        setCurrent(document)
        setRenderState(missing ? initialPdfState : startRendering)
    }

    useLayoutEffect(() => {
        adopted.current = undefined
    })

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
            engine: () => latest.current.engine,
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
            onError: (error) => latest.current.onError?.(error),
        })
    }, [current, engineValue, delay, latest])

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
