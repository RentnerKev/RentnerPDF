import { useEffect, useState } from 'react'
import { openPdf, type PdfViewerDocument } from '../../viewer.ts'
import type { PdfViewerProps, ViewerDocumentState } from '../Types/viewer.ts'

const opening: ViewerDocumentState = { status: 'opening' }

export function usePdfViewerDocument(
    source: PdfViewerProps['source'],
    assetBaseUrl: string | undefined,
    onError: (error: unknown) => void,
): ViewerDocumentState {
    const input = 'document' in source ? source.document : source
    const direct = 'document' in source
    const [result, setResult] = useState<{
        readonly input: typeof input
        readonly assetBaseUrl: string | undefined
        readonly state: ViewerDocumentState
    }>()

    useEffect(() => {
        const controller = new AbortController()
        let opened: PdfViewerDocument | undefined
        setResult(undefined)
        const complete = async () => {
            try {
                // The input is narrowed by the byte/document split above.
                const request = (
                    direct ? { document: input } : input
                ) as PdfViewerProps['source']
                const document = await openPdf(request, {
                    assetBaseUrl,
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
                    input,
                    assetBaseUrl,
                    state: { status: 'ready', document, sizes },
                })
            } catch (error) {
                opened?.close()
                opened = undefined
                if (controller.signal.aborted) return
                setResult({ input, assetBaseUrl, state: { status: 'failed' } })
                onError(error)
            }
        }
        void complete()
        return () => {
            controller.abort()
            opened?.close()
        }
    }, [input, direct, assetBaseUrl, onError])

    if (result?.input !== input || result.assetBaseUrl !== assetBaseUrl) {
        return opening
    }
    return result.state
}
