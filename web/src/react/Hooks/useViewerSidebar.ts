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
    const pageCount = document.pageCount
    const [range, setRange] = useState<readonly [number, number]>([0, 0])
    const [outline, setOutline] = useState<{
        readonly document: PdfViewerDocument
        readonly items?: readonly PdfOutlineItem[]
    }>()
    const currentOutline = outline?.document === document ? outline : undefined

    const updateRange = useCallback(
        (scrollTop: number, clientHeight: number) => {
            const [first, end] = visibleThumbnailRange(
                pageCount,
                scrollTop,
                clientHeight,
            )
            setRange((current) =>
                current[0] === first && current[1] === end
                    ? current
                    : [first, end],
            )
        },
        [pageCount],
    )

    const handleScroll = useCallback(() => {
        const element = thumbnails.current as SidebarViewport | null
        if (element === null) return
        updateRange(element.scrollTop, element.clientHeight)
    }, [updateRange])

    useLayoutEffect(() => {
        const element = thumbnails.current as SidebarViewport | null
        if (element === null) return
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
        let scrollTop = element.scrollTop
        const height = element.clientHeight
        const top = activePage * thumbnailRowHeight
        if (top < scrollTop) {
            scrollTop = top
            element.scrollTop = scrollTop
        } else if (top + thumbnailRowHeight > scrollTop + height) {
            scrollTop = top + thumbnailRowHeight - height
            element.scrollTop = scrollTop
        }
        updateRange(scrollTop, height)
    }, [activePage, tab, updateRange])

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

    return {
        state: {
            first: range[0],
            end: range[1],
            outline: currentOutline,
        },
        handler: { handleScroll },
        refs: { thumbnails },
    }
}
