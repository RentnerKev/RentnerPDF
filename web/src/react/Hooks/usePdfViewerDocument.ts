import { useEffect, useMemo, useRef, useState } from 'react'
import { openPdf, type PdfViewerDocument } from '../../viewer/core.ts'
import type { PdfViewerProps, ViewerDocumentState } from '../Types/viewer.ts'

const opening: ViewerDocumentState = { status: 'opening' }

export function usePdfViewerDocument(
    source: PdfViewerProps['source'],
    assetBaseUrl: string | undefined,
    onError: (error: unknown) => void,
    password?: string,
    onProgress?: PdfViewerProps['onProgress'],
    rangeRequests?: boolean,
): ViewerDocumentState {
    const report = useRef(onProgress)
    useEffect(() => {
        report.current = onProgress
    }, [onProgress])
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
            password,
            rangeRequests,
        }),
        [assetBaseUrl, direct, input, password, rangeRequests],
    )
    const [result, setResult] = useState<{
        readonly request: typeof request
        readonly state: ViewerDocumentState
    }>()

    useEffect(() => {
        const controller = new AbortController()
        let opened: PdfViewerDocument | undefined
        setResult((previous) => (previous === undefined ? previous : undefined))
        const complete = async () => {
            try {
                const document = await openPdf(request.source, {
                    assetBaseUrl: request.assetBaseUrl,
                    password: request.password,
                    rangeRequests: request.rangeRequests,
                    onProgress(progress) {
                        if (controller.signal.aborted) return
                        if (!opened)
                            setResult({
                                request,
                                state: { status: 'opening', progress },
                            })
                        report.current?.(progress)
                    },
                    onPassword(incorrect) {
                        return new Promise<string>((resolve) => {
                            setResult({
                                request,
                                state: {
                                    status: 'password',
                                    incorrect,
                                    submit(value) {
                                        if (controller.signal.aborted) return
                                        setResult({ request, state: opening })
                                        resolve(value)
                                    },
                                },
                            })
                        })
                    },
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
