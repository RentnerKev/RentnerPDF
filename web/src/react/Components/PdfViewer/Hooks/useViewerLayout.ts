import { useEffect, useMemo, useRef, useState } from 'react'
import { openPdf, type PdfSource } from '../../../../viewer/core.ts'
import { retireDocument } from '../../../../viewer/internal-document.ts'
import type { InternalViewerDocument } from '../../../../viewer/Types/document.types.ts'
import type { ViewerDocumentState } from '../Types/viewer.types.ts'
import { opening, pageSizes } from './useViewerFile.ts'

export type ViewerLayoutSource = Extract<
    PdfSource,
    { readonly document: unknown }
>

/**
 * Opens RentnerPDF documents one after another. The last one stays on the
 * screen until the next layout is ready, or when that fails.
 */
export function useViewerLayout(
    source: ViewerLayoutSource | undefined,
    assetBaseUrl: string | undefined,
    onError: (error: unknown) => void,
): ViewerDocumentState {
    const isActive = source !== undefined
    const session = useMemo(
        () => ({ isActive, assetBaseUrl }),
        [isActive, assetBaseUrl],
    )
    const [result, setResult] = useState<{
        readonly session: object
        readonly state: ViewerDocumentState
    }>()
    const queue = useRef<(next: ViewerLayoutSource) => void>(undefined)
    /** Oldest first; a commit releases what came before its document. */
    const opened = useRef(new Set<InternalViewerDocument>())

    useEffect(() => {
        setResult((previous) => (previous === undefined ? previous : undefined))
        if (!session.isActive) return
        const documents = opened.current
        const controller = new AbortController()
        const { signal } = controller
        let waiting: ViewerLayoutSource | undefined
        let isOpening = false
        async function open() {
            isOpening = true
            // An edit does not interrupt the layout in progress, so the pages
            // keep up with continuous typing.
            while (waiting !== undefined && !signal.aborted) {
                const next = waiting
                waiting = undefined
                try {
                    // eslint-disable-next-line no-await-in-loop -- One layout at a time.
                    const document = await openPdf(next, {
                        assetBaseUrl: session.assetBaseUrl,
                        signal,
                    })
                    documents.add(document)
                    const sizes = pageSizes(document)
                    setResult({
                        session,
                        state: { status: 'ready', document, sizes, session },
                    })
                } catch (error) {
                    if (signal.aborted) return
                    setResult((previous) =>
                        previous?.state.status === 'ready'
                            ? previous
                            : { session, state: { status: 'failed' } },
                    )
                    onError(error)
                }
            }
            isOpening = false
        }
        queue.current = (next) => {
            waiting = next
            if (!isOpening) void open()
        }
        return () => {
            queue.current = undefined
            controller.abort()
            for (const document of documents) document.close()
            documents.clear()
        }
    }, [session, onError])

    useEffect(() => {
        if (source !== undefined) queue.current?.(source)
    }, [session, source, onError])

    const document =
        result?.state.status === 'ready' ? result.state.document : undefined
    useEffect(() => {
        if (document === undefined) return
        for (const older of opened.current) {
            if (older === document) break
            // A download of the older revision finishes first.
            if (older[retireDocument]) older[retireDocument]()
            else older.close()
            opened.current.delete(older)
        }
    }, [document])

    return result?.session === session ? result.state : opening
}
