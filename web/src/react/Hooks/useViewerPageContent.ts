import { useEffect, useState } from 'react'
import type { PdfPageContent, PdfViewerDocument } from '../../viewer/core.ts'

export function useViewerPageContent(
    document: PdfViewerDocument,
    index: number,
    onError: (error: unknown) => void,
): PdfPageContent | undefined {
    const [result, setResult] = useState<{
        readonly pdf: PdfViewerDocument
        readonly index: number
        readonly content: PdfPageContent
    }>()

    useEffect(() => {
        const controller = new AbortController()
        const { signal } = controller
        const extract = async () => {
            try {
                const content = await document.getPageContent(index, { signal })
                if (!signal.aborted)
                    setResult({ pdf: document, index, content })
            } catch (error) {
                if (!signal.aborted) onError(error)
            }
        }
        void extract()
        return () => controller.abort()
    }, [document, index, onError])

    return result?.pdf === document && result.index === index
        ? result.content
        : undefined
}
