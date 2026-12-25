import { useEffect, useMemo, useRef, useState } from 'react'
import { expectPdf, openViewerSource } from '../../../../viewer/client.ts'
import type {
    PdfPageSize,
    PdfSource,
    PdfViewerDocument,
} from '../../../../viewer/core.ts'
import type {
    PdfViewerProps,
    ViewerDocumentState,
} from '../Types/viewer.types.ts'

export type ViewerFileSource = Exclude<
    PdfViewerProps['source'],
    { readonly document: unknown }
>

export const opening: ViewerDocumentState = { status: 'opening' }

export function pageSizes(document: PdfViewerDocument): PdfPageSize[] {
    return Array.from({ length: document.pageCount }, (_, index) =>
        document.getPageSize(index),
    )
}

/** Opens a PDF or XML file; each source starts over. */
export function useViewerFile(
    source: ViewerFileSource | undefined,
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
    const input =
        typeof source === 'object' && 'href' in source ? source.href : source
    // The first page waits for the engine, so it does not wait for the effect.
    useState(() => expectPdf(input, assetBaseUrl))
    // Key the result to this attempt so switching away and back to the same
    // source never revives a document that a previous effect has closed.
    const request = useMemo(
        () => ({
            source: input,
            assetBaseUrl,
            password,
            rangeRequests,
        }),
        [assetBaseUrl, input, password, rangeRequests],
    )
    const [result, setResult] = useState<{
        readonly request: typeof request
        readonly state: ViewerDocumentState
    }>()

    useEffect(() => {
        setResult((previous) => (previous === undefined ? previous : undefined))
        const file = request.source
        if (file === undefined) return
        const controller = new AbortController()
        let opened: PdfViewerDocument | undefined
        async function complete(source: PdfSource) {
            try {
                const document = await openViewerSource(source, {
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
                if ('xml' in document) {
                    // XML has no worker to close.
                    if (!controller.signal.aborted)
                        setResult({
                            request,
                            state: { status: 'xml', file: document },
                        })
                    return
                }
                if (controller.signal.aborted) {
                    document.close()
                    return
                }
                opened = document
                const sizes = pageSizes(document)
                setResult({
                    request,
                    state: {
                        status: 'ready',
                        document,
                        sizes,
                        session: document,
                    },
                })
            } catch (error) {
                opened?.close()
                opened = undefined
                if (controller.signal.aborted) return
                setResult({ request, state: { status: 'failed' } })
                onError(error)
            }
        }
        void complete(file)
        return () => {
            controller.abort()
            opened?.close()
        }
    }, [onError, request])

    return result?.request === request ? result.state : opening
}
