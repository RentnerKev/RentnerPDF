import {
    useCallback,
    useEffect,
    useLayoutEffect,
    useRef,
    useState,
} from 'react'
import type { PdfOutlineItem, PdfViewerDocument } from '../../viewer/core.ts'
import type { PdfViewerSidebarTab } from '../Types/viewer.ts'
import { thumbnailRowHeight, visibleThumbnailRange } from '../viewer-layout.ts'

interface SidebarViewport {
    scrollTop: number
    readonly clientHeight: number
}

const browser = globalThis as unknown as {
    readonly ResizeObserver?: new (onResize: () => void) => {
        observe(element: SidebarViewport): void
        disconnect(): void
    }
}

export function useViewerSidebar(
    document: PdfViewerDocument,
    tab: PdfViewerSidebarTab,
    activePage: number,
    onError: (error: unknown) => void,
) {
    const thumbnails = useRef<HTMLDivElement>(null)
    const [viewport, setViewport] = useState({ top: 0, height: 0 })
    const [outline, setOutline] = useState<{
        readonly document: PdfViewerDocument
        readonly items?: readonly PdfOutlineItem[]
    }>()
    const currentOutline = outline?.document === document ? outline : undefined
    const handleScroll = useCallback(() => {
        const element = thumbnails.current as SidebarViewport | null
        if (element === null) return
        const top = element.scrollTop
        const height = element.clientHeight
        setViewport((current) =>
            current.top === top && current.height === height
                ? current
                : { top, height },
        )
    }, [])

    useLayoutEffect(() => {
        const element = thumbnails.current as SidebarViewport | null
        if (element === null) return
        handleScroll()
        const observer =
            browser.ResizeObserver === undefined
                ? undefined
                : new browser.ResizeObserver(handleScroll)
        observer?.observe(element)
        return () => observer?.disconnect()
    }, [tab, handleScroll])

    useLayoutEffect(() => {
        const element = thumbnails.current as SidebarViewport | null
        if (element === null) return
        const top = activePage * thumbnailRowHeight
        if (top < element.scrollTop) element.scrollTop = top
        else if (
            top + thumbnailRowHeight >
            element.scrollTop + element.clientHeight
        )
            element.scrollTop = top + thumbnailRowHeight - element.clientHeight
        handleScroll()
    }, [activePage, tab, handleScroll])

    useEffect(() => {
        if (tab !== 'outline' || currentOutline !== undefined) return
        const controller = new AbortController()
        const { signal } = controller
        const load = async () => {
            try {
                const items = await document.getOutline({
                    signal,
                    priority: 'background',
                })
                if (!signal.aborted) setOutline({ document, items })
            } catch (error) {
                if (signal.aborted) return
                setOutline({ document })
                onError(error)
            }
        }
        void load()
        return () => controller.abort()
    }, [document, tab, currentOutline, onError])

    const [first, end] = visibleThumbnailRange(
        document.pageCount,
        viewport.top,
        viewport.height,
    )
    return {
        state: {
            first,
            end,
            outline: currentOutline,
        },
        handler: { handleScroll },
        refs: { thumbnails },
    }
}
