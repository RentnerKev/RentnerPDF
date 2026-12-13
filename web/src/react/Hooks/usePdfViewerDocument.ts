import { useEffect, useMemo, useState } from 'react'
import { openPdf, type PdfViewerDocument } from '../../viewer/core.ts'
import type { PdfViewerProps, ViewerDocumentState } from '../Types/viewer.ts'

const opening: ViewerDocumentState = { status: 'opening' }

export function usePdfViewerDocument(
    source: PdfViewerProps['source'],
    assetBaseUrl: string | undefined,
    onError: (error: unknown) => void,
): ViewerDocumentState {
    const direct = typeof source !== 'string' && 'document' in source
    const input =
        typeof source === 'string'
            ? source
            : 'href' in source
              ? source.href
              : direct
                ? source.document
                : source
    // Key the result to this attempt so switching away and back to the same
    // source never revives a document that a previous effect has closed.
    const request = useMemo(
        () => ({
            source: (direct
                ? { document: input }
                : input) as PdfViewerProps['source'],
            assetBaseUrl,
        }),
        [assetBaseUrl, direct, input],
    )
    const [result, setResult] = useState<{
        readonly request: typeof request
        readonly state: ViewerDocumentState
    }>()

    useEffect(() => {
        const controller = new AbortController()
        let opened: PdfViewerDocument | undefined
        setResult(undefined)
        const complete = async () => {
            try {
                const document = await openPdf(request.source, {
                    assetBaseUrl: request.assetBaseUrl,
                    signal: controller.signal,
                })
                if (controller.signal.aborted) {
                    document.close()
                    return
                }
                opened = document
                const sizes = Array.from(
                    { length: document.pageCount },
                    (_, index) => document.getPageSize(index),
                )
                setResult({
                    request,
                    state: { status: 'ready', document, sizes },
                })
            } catch (error) {
                opened?.close()
                opened = undefined
                if (controller.signal.aborted) return
                setResult({ request, state: { status: 'failed' } })
                onError(error)
            }
        }
        void complete()
        return () => {
            controller.abort()
            opened?.close()
        }
    }, [onError, request])

    return result?.request === request ? result.state : opening
}
