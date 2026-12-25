import { useEffect, useMemo, useState } from 'react'
import type {
    PdfPageContent,
    PdfViewerDocument,
} from '../../../../viewer/core.ts'
import { safeViewerLink } from '../viewer-links.ts'

const browser = globalThis as {
    requestAnimationFrame?(callback: () => void): number
}

export function useViewerPageContent(
    document: PdfViewerDocument,
    session: object,
    index: number,
    onError: (error: unknown) => void,
) {
    const [result, setResult] = useState<{
        readonly session: object
        readonly index: number
        readonly content: PdfPageContent
    }>()

    useEffect(() => {
        const controller = new AbortController()
        const { signal } = controller
        async function extract() {
            try {
                const content = await document.getPageContent(index, { signal })
                if (!signal.aborted) setResult({ session, index, content })
            } catch (error) {
                if (!signal.aborted) onError(error)
            }
        }
        // Text, links and form fields are not part of the page pixels. Start
        // their extraction after the next frame so the painted canvas
        // reaches the screen before the worker and the text layer add work.
        function start() {
            if (!signal.aborted) void extract()
        }
        if (browser.requestAnimationFrame)
            browser.requestAnimationFrame(() => setTimeout(start, 0))
        else start()
        return () => controller.abort()
    }, [document, session, index, onError])

    // The text of the last revision stays until the page has a newer one.
    const content =
        result?.session === session && result.index === index
            ? result.content
            : undefined
    const links = content?.links
    const safeLinks = useMemo(
        () =>
            links?.map((link) =>
                'href' in link ? safeViewerLink(link.href) : undefined,
            ),
        [links],
    )
    return { state: { content, safeLinks } }
}
