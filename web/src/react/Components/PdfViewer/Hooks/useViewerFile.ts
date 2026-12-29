import { useEffect, useMemo, useState } from 'react'
import { expectPdf, openViewerSource } from '../../../../viewer/client.ts'
import type {
    PdfPageSize,
    PdfSource,
    PdfViewerDocument,
} from '../../../../viewer/core.ts'
import { useLatest } from '../../../Hooks/useLatest.ts'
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
    const report = useLatest(onProgress)
    const input =
        typeof source === 'object' && 'href' in source ? source.href : source
    // The first page waits for the engine, so it does not wait for the effect.
    useState(() => expectPdf(input, assetBaseUrl, rangeRequests))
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
        const { signal } = controller
        let opened: PdfViewerDocument | undefined
        function show(state: ViewerDocumentState) {
            setResult({ request, state })
        }
        async function complete(source: PdfSource) {
            try {
                const document = await openViewerSource(source, {
                    assetBaseUrl: request.assetBaseUrl,
                    password: request.password,
                    rangeRequests: request.rangeRequests,
                    onProgress(progress) {
                        if (signal.aborted) return
                        if (!opened) show({ status: 'opening', progress })
                        report.current?.(progress)
                    },
                    onPassword(incorrect) {
                        return new Promise<string>((resolve) => {
                            show({
                                status: 'password',
                                incorrect,
                                submit(value) {
                                    if (signal.aborted) return
                                    show(opening)
                                    resolve(value)
                                },
                            })
                        })
                    },
                    signal,
                })
                if ('xml' in document) {
                    // XML has no worker to close.
                    if (!signal.aborted) show({ status: 'xml', file: document })
                    return
                }
                if (signal.aborted) {
                    document.close()
                    return
                }
                opened = document
                const sizes = pageSizes(document)
                show({ status: 'ready', document, sizes, session: document })
            } catch (error) {
                opened?.close()
                opened = undefined
                if (signal.aborted) return
                show({ status: 'failed' })
                onError(error)
            }
        }
        void complete(file)
        return () => {
            controller.abort()
            opened?.close()
        }
    }, [onError, report, request])

    return result?.request === request ? result.state : opening
}
