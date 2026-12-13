import { useCallback, useLayoutEffect, useMemo, useRef, useState } from 'react'
import type {
    PdfViewerLogicResult,
    PdfViewerProps,
    ViewerLayout,
} from '../Types/viewer.ts'
import {
    layoutViewerPages,
    normalizeViewerScale,
    pageInset,
    viewerPageAt,
    viewerScrollHeight,
    viewerZoomStops,
    visibleViewerPages,
} from '../viewer-layout.ts'
import { usePdfViewerDocument } from './usePdfViewerDocument.ts'

// Keep the package's server-side TypeScript entry points independent of lib.dom.
interface ScrollViewport {
    scrollTop: number
    scrollLeft: number
    readonly scrollWidth: number
    readonly clientWidth: number
    readonly clientHeight: number
}

const browser = globalThis as unknown as {
    readonly devicePixelRatio?: number
    readonly ResizeObserver?: new (callback: () => void) => {
        observe(element: ScrollViewport): void
        disconnect(): void
    }
    addEventListener?(event: 'resize', callback: () => void): void
    removeEventListener?(event: 'resize', callback: () => void): void
}

const emptyLayout: ViewerLayout = { pages: [], width: 0, height: 0 }

export function usePdfViewerLogic({
    source,
    assetBaseUrl,
    onError,
    initialScale,
}: PdfViewerProps): PdfViewerLogicResult {
    const viewport = useRef<HTMLDivElement>(null)
    const reportError = useRef(onError)
    const nextScroll = useRef<{ top: number; horizontalCenter: number }>(
        undefined,
    )
    const [viewportState, setViewportState] = useState({
        top: 0,
        width: 0,
        height: 0,
        ratio: 1,
    })
    const [selectedScale, setScale] = useState(() =>
        initialScale === undefined
            ? undefined
            : normalizeViewerScale(initialScale),
    )
    const [pageEntry, setPageEntry] = useState<string>()

    useLayoutEffect(() => {
        reportError.current = onError
    }, [onError])

    const handleError = useCallback((error: unknown) => {
        reportError.current?.(error)
    }, [])

    const document = usePdfViewerDocument(
        source,
        assetBaseUrl?.toString(),
        handleError,
    )
    const sizes = document.status === 'ready' ? document.sizes : undefined
    // Fit narrow panes until the reader selects a zoom level. A wide pane
    // keeps the normal 1:1 scale instead of enlarging the document.
    const firstPage = sizes?.[0]
    const scale =
        selectedScale ??
        (firstPage && viewportState.width > 0
            ? normalizeViewerScale(
                  Math.min(
                      1,
                      (viewportState.width - 2 * pageInset) / firstPage.width,
                  ),
              )
            : 1)
    const layout = useMemo(
        () =>
            sizes === undefined ? emptyLayout : layoutViewerPages(sizes, scale),
        [scale, sizes],
    )
    const pageCount = layout.pages.length
    const activePage = viewerPageAt(layout.pages, viewportState.top + pageInset)
    const contentHeight = viewerScrollHeight(layout, viewportState.height)
    const zoom = viewerZoomStops(scale)

    const handleScroll = useCallback(() => {
        const element = viewport.current as ScrollViewport | null
        if (element === null) return
        const top = element.scrollTop
        const width = element.clientWidth
        const height = element.clientHeight
        const ratio = Math.max(1, Math.min(2, browser.devicePixelRatio ?? 1))
        setViewportState((previous) =>
            previous.top === top &&
            previous.width === width &&
            previous.height === height &&
            previous.ratio === ratio
                ? previous
                : { top, width, height, ratio },
        )
    }, [])

    useLayoutEffect(() => {
        const element = viewport.current as ScrollViewport | null
        if (element === null) return
        handleScroll()
        const observer =
            browser.ResizeObserver === undefined
                ? undefined
                : new browser.ResizeObserver(handleScroll)
        observer?.observe(element)
        browser.addEventListener?.('resize', handleScroll)
        return () => {
            observer?.disconnect()
            browser.removeEventListener?.('resize', handleScroll)
        }
    }, [handleScroll])

    useLayoutEffect(() => {
        const element = viewport.current as ScrollViewport | null
        if (element === null) return
        nextScroll.current = undefined
        element.scrollTop = 0
        element.scrollLeft = (element.scrollWidth - element.clientWidth) / 2
        setPageEntry(undefined)
        handleScroll()
    }, [sizes, handleScroll])

    useLayoutEffect(() => {
        const element = viewport.current as ScrollViewport | null
        const scroll = nextScroll.current
        if (element === null || scroll === undefined) return
        nextScroll.current = undefined
        element.scrollTop = scroll.top
        element.scrollLeft =
            scroll.horizontalCenter * element.scrollWidth -
            element.clientWidth / 2
        handleScroll()
    }, [layout, handleScroll])

    const goToPage = (index: number) => {
        const page = layout.pages[index]
        const element = viewport.current as ScrollViewport | null
        if (element === null || page === undefined) return
        element.scrollTop = page.top - pageInset
        const center = element.scrollWidth / 2
        if (
            element.scrollLeft + element.clientWidth <=
                center - page.width / 2 ||
            element.scrollLeft >= center + page.width / 2
        ) {
            element.scrollLeft = center - element.clientWidth / 2
        }
        setPageEntry(undefined)
        handleScroll()
    }

    const commitPage = () => {
        if (pageEntry === undefined) return
        const parsed = Number(pageEntry)
        if (/^\d+$/.test(pageEntry.trim()) && Number.isSafeInteger(parsed)) {
            goToPage(Math.min(pageCount, Math.max(1, parsed)) - 1)
        }
        setPageEntry(undefined)
    }

    const changeZoom = (nextScale: number | undefined) => {
        const element = viewport.current as ScrollViewport | null
        const page = layout.pages[activePage]
        if (
            nextScale === undefined ||
            sizes === undefined ||
            element === null ||
            page === undefined
        )
            return
        const target = layoutViewerPages(sizes, nextScale)
        const nextPage = target.pages[activePage]
        if (nextPage === undefined) return
        const section = Math.max(
            0,
            Math.min(
                1,
                (element.scrollTop + pageInset - page.top) / page.height,
            ),
        )
        const top = Math.min(
            nextPage.top - pageInset + section * nextPage.height,
            Math.max(
                0,
                viewerScrollHeight(target, element.clientHeight) -
                    element.clientHeight,
            ),
        )
        nextScroll.current = {
            top,
            horizontalCenter:
                (element.scrollLeft + element.clientWidth / 2) /
                Math.max(1, element.scrollWidth),
        }
        setViewportState((previous) => ({ ...previous, top }))
        setScale(nextScale)
    }

    return {
        state: {
            document,
            pages: visibleViewerPages(
                layout,
                viewportState.top,
                viewportState.height,
                scale,
                viewportState.ratio,
            ),
            contentWidth: layout.width,
            contentHeight,
            pageEntry:
                pageEntry ?? (pageCount > 0 ? String(activePage + 1) : ''),
            pageCount,
            canGoBack: activePage > 0,
            canGoForward: activePage + 1 < pageCount,
            zoomLabel: `${Math.round(scale * 100)}%`,
            canZoomOut: pageCount > 0 && zoom.below !== undefined,
            canZoomIn: pageCount > 0 && zoom.above !== undefined,
        },
        handler: {
            handleScroll,
            handlePreviousPage: () => goToPage(activePage - 1),
            handleNextPage: () => goToPage(activePage + 1),
            handlePageEntry: (event) => {
                const input = event.currentTarget as unknown as {
                    readonly value: string
                }
                setPageEntry(input.value)
            },
            handlePageCommit: commitPage,
            handlePageKey: (event) => {
                if (event.key === 'Enter') {
                    event.preventDefault()
                    commitPage()
                }
                if (event.key === 'Escape' && pageEntry !== undefined) {
                    event.preventDefault()
                    setPageEntry(undefined)
                }
            },
            handleZoomOut: () => changeZoom(zoom.below),
            handleZoomIn: () => changeZoom(zoom.above),
            handleError,
        },
        refs: { viewport },
    }
}
