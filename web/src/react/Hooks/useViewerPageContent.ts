import { useEffect, useState } from 'react'
import type { PdfPageContent, PdfViewerDocument } from '../../viewer/core.ts'

const browser = globalThis as {
    requestAnimationFrame?(callback: () => void): number
}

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
        // Text, links and form fields are not part of the page pixels. Start
        // their extraction after the next frame so the painted canvas
        // reaches the screen before the worker and the text layer add work.
        const start = () => {
            if (!signal.aborted) void extract()
        }
        if (browser.requestAnimationFrame)
            browser.requestAnimationFrame(() => setTimeout(start, 0))
        else start()
        return () => controller.abort()
    }, [document, index, onError])

    return result?.pdf === document && result.index === index
        ? result.content
        : undefined
}
