import { useEffect, useState } from 'react'
import type {
    PdfOutlineItem,
    PdfViewerDocument,
} from '../../../../viewer/core.ts'
import type { PdfViewerSidebarTab } from '../Types/viewer.types.ts'
import { useThumbnailList } from './useThumbnailList.ts'

export function useViewerSidebar(
    document: PdfViewerDocument,
    session: object,
    tab: PdfViewerSidebarTab,
    activePage: number,
    onError: (error: unknown) => void,
) {
    const thumbnails = useThumbnailList(
        document.pageCount,
        activePage,
        tab === 'thumbnails',
    )
    const [outline, setOutline] = useState<{
        readonly document: PdfViewerDocument
        readonly session: object
        readonly items?: readonly PdfOutlineItem[]
    }>()
    const currentOutline = outline?.session === session ? outline : undefined
    const isLoaded = outline?.document === document

    useEffect(() => {
        if (tab !== 'outline' || isLoaded) return
        const controller = new AbortController()
        const { signal } = controller
        const load = async () => {
            try {
                const items = await document.getOutline({
                    signal,
                    priority: 'background',
                })
                if (!signal.aborted) setOutline({ document, session, items })
            } catch (error) {
                if (signal.aborted) return
                setOutline({ document, session })
                onError(error)
            }
        }
        void load()
        return () => controller.abort()
    }, [document, session, tab, isLoaded, onError])

    return {
        state: { ...thumbnails.state, outline: currentOutline },
        handler: thumbnails.handler,
        refs: { thumbnails: thumbnails.refs.list },
    }
}
