import {
    useCallback,
    useLayoutEffect,
    useMemo,
    useRef,
    useState,
    type KeyboardEvent,
} from 'react'
import type {
    PdfViewerLogicResult,
    PdfViewerPageMode,
    PdfViewerProps,
    PdfViewerSidebarTab,
    PdfViewerTheme,
    ViewerLayout,
    ViewerPageNavigation,
    ViewerRotation,
} from '../Types/viewer.ts'
import { viewerCommand, viewerToolbarOptions } from '../viewer-commands.ts'
import {
    activeViewerPage,
    fitViewerScale,
    layoutViewerPages,
    normalizeViewerScale,
    pageInset,
    rotateViewerPage,
    viewerDestination,
    viewerPageProgress,
    viewerScrollHeight,
    viewerZoomStops,
    visibleViewerPages,
} from '../viewer-layout.ts'
import { usePdfViewerDocument } from './usePdfViewerDocument.ts'
import { useViewerFiles } from './useViewerFiles.ts'
import { useViewerForms } from './useViewerForms.ts'
import { useViewerFullscreen } from './useViewerFullscreen.ts'
import { useViewerSearch } from './useViewerSearch.ts'

// Keep the package's server-side TypeScript entry points independent of lib.dom.
interface ScrollViewport {
    scrollTop: number
    scrollLeft: number
    readonly scrollWidth: number
    readonly clientWidth: number
    readonly clientHeight: number
    focus(options: { readonly preventScroll: boolean }): void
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
    toolbar,
    fileName,
    sidebar,
    initialPageMode = 'single',
    theme: initialTheme = 'auto',
    password,
    onProgress,
    rangeRequests,
    onFormChange,
}: PdfViewerProps): PdfViewerLogicResult {
    const viewer = useRef<HTMLElement>(null)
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
    const [selectedPage, setSelectedPage] = useState<number>()
    const [rotation, setRotation] = useState<ViewerRotation>(0)
    const [pageMode, setPageMode] = useState<PdfViewerPageMode>(initialPageMode)
    const [theme, setTheme] = useState<PdfViewerTheme>(initialTheme)
    useLayoutEffect(() => setTheme(initialTheme), [initialTheme])
    const [sidebarState, setSidebar] = useState<{
        open: boolean
        tab: PdfViewerSidebarTab
    }>(() =>
        typeof sidebar === 'string'
            ? { open: true, tab: sidebar }
            : { open: false, tab: 'thumbnails' },
    )
    const sidebarEnabled = sidebar !== false
    const sidebarTab =
        sidebarEnabled && sidebarState.open ? sidebarState.tab : undefined

    useLayoutEffect(() => {
        reportError.current = onError
    }, [onError])

    useLayoutEffect(() => {
        setTheme(initialTheme)
    }, [initialTheme])

    const handleError = useCallback((error: unknown) => {
        reportError.current?.(error)
    }, [])

    const document = usePdfViewerDocument(
        source,
        assetBaseUrl?.toString(),
        handleError,
        password,
        onProgress,
        rangeRequests,
    )
    const sizes = document.status === 'ready' ? document.sizes : undefined
    // Fit narrow panes until the reader selects a zoom level. A wide pane
    // keeps the normal 1:1 scale instead of enlarging the document.
    const scale =
        selectedScale ??
        fitViewerScale(
            sizes?.[0],
            viewportState.width,
            rotation,
            pageMode === 'spread' ? sizes?.[1] : undefined,
        )
    const layout = useMemo(
        () =>
            sizes === undefined
                ? emptyLayout
                : layoutViewerPages(sizes, scale, rotation, pageMode),
        [scale, sizes, rotation, pageMode],
    )
    const pageCount = layout.pages.length
    const activePage = activeViewerPage(
        layout,
        viewportState.top + pageInset,
        selectedPage,
    )
    const contentHeight = viewerScrollHeight(layout, viewportState.height)
    const zoom = viewerZoomStops(scale)
    const tools = viewerToolbarOptions(toolbar)
    const geometry = useRef<{
        layout: ViewerLayout
        scale: number
        rotation: ViewerRotation
        sizes: typeof sizes
    }>({ layout: emptyLayout, scale: 1, rotation: 0, sizes: undefined })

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
        const previous = geometry.current
        if (previous.layout === layout && previous.sizes === sizes) return
        // Fit-to-width changes on resize and fullscreen must keep the
        // current page and vertical position, just as a manual zoom does.
        if (
            previous.sizes === sizes &&
            previous.rotation === rotation &&
            previous.scale !== scale &&
            nextScroll.current === undefined
        ) {
            const index = activeViewerPage(
                previous.layout,
                viewportState.top + pageInset,
                selectedPage,
            )
            const oldPage = previous.layout.pages[index]
            const nextPage = layout.pages[index]
            if (oldPage !== undefined && nextPage !== undefined) {
                nextScroll.current = {
                    top:
                        nextPage.top -
                        pageInset +
                        viewerPageProgress(oldPage, viewportState.top) *
                            nextPage.height,
                    horizontalCenter: 0.5,
                }
            }
        }
        geometry.current = { layout, scale, rotation, sizes }
    }, [layout, scale, rotation, sizes, viewportState.top, selectedPage])

    const goToPage = useCallback<ViewerPageNavigation>(
        (index, top, left) => {
            const current = geometry.current
            const page = current.layout.pages[index]
            const element = viewport.current as ScrollViewport | null
            if (element === null || page === undefined) return
            const point =
                top === undefined && left === undefined
                    ? undefined
                    : viewerDestination(
                          page,
                          current.scale,
                          current.rotation,
                          top ?? 0,
                          left ?? 0,
                      )
            const offset = Math.min(
                point?.top ?? 0,
                Math.max(0, page.height - 1),
            )
            element.scrollTop = page.top - pageInset + offset

            const center = element.scrollWidth / 2 + page.centerOffset
            const pageLeft = center - page.width / 2
            const targetLeft =
                point === undefined ? center : pageLeft + point.left
            const visibleLeft = element.scrollLeft
            const visibleRight = visibleLeft + element.clientWidth
            const horizontalJump =
                point === undefined
                    ? visibleRight <= pageLeft ||
                      visibleLeft >= pageLeft + page.width
                    : targetLeft < visibleLeft + pageInset ||
                      targetLeft > visibleRight - pageInset
            if (horizontalJump)
                element.scrollLeft = targetLeft - element.clientWidth / 2
            setPageEntry(undefined)
            setSelectedPage(index)
            handleScroll()
        },
        [handleScroll],
    )

    const pdf = document.status === 'ready' ? document.document : undefined
    const search = useViewerSearch(
        tools.search ? pdf : undefined,
        goToPage,
        handleError,
    )
    const forms = useViewerForms(pdf, onFormChange)
    const files = useViewerFiles(pdf, source, handleError, fileName, forms)
    const fullscreen = useViewerFullscreen(viewer, handleError)
    const { close: resetSearch, isOpen: searchIsOpen } = search
    const closeSearch = () => {
        resetSearch()
        const element = viewport.current as ScrollViewport | null
        element?.focus({ preventScroll: true })
    }

    useLayoutEffect(() => {
        if (!tools.search && searchIsOpen) resetSearch()
    }, [resetSearch, searchIsOpen, tools.search])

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
        setSelectedPage(undefined)
        setRotation(0)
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

    const commitPage = () => {
        if (pageEntry === undefined) return
        const parsed = Number(pageEntry)
        if (/^\d+$/.test(pageEntry.trim()) && Number.isSafeInteger(parsed)) {
            goToPage(Math.min(pageCount, Math.max(1, parsed)) - 1)
        }
        setPageEntry(undefined)
    }

    const changeView = (
        nextSelectedScale: number | undefined,
        nextRotation: ViewerRotation,
        nextPageMode = pageMode,
    ) => {
        const element = viewport.current as ScrollViewport | null
        const page = layout.pages[activePage]
        if (sizes === undefined || element === null || page === undefined)
            return
        const nextScale =
            nextSelectedScale ??
            fitViewerScale(
                sizes[0],
                element.clientWidth,
                nextRotation,
                nextPageMode === 'spread' ? sizes[1] : undefined,
            )
        const target = layoutViewerPages(
            sizes,
            nextScale,
            nextRotation,
            nextPageMode,
        )
        const nextPage = target.pages[activePage]
        if (nextPage === undefined) return
        const arrangementChanged =
            rotation !== nextRotation || pageMode !== nextPageMode
        const section =
            rotation === nextRotation
                ? viewerPageProgress(page, element.scrollTop)
                : 0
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
            horizontalCenter: arrangementChanged
                ? 0.5 +
                  nextPage.centerOffset /
                      Math.max(target.width, element.clientWidth)
                : (element.scrollLeft + element.clientWidth / 2) /
                  Math.max(1, element.scrollWidth),
        }
        setViewportState((previous) => ({ ...previous, top }))
        setScale(nextSelectedScale)
        setRotation(nextRotation)
        setPageMode(nextPageMode)
        if (arrangementChanged) setSelectedPage(activePage)
    }

    const zoomOut = () => {
        if (zoom.below !== undefined) changeView(zoom.below, rotation)
    }
    const zoomIn = () => {
        if (zoom.above !== undefined) changeView(zoom.above, rotation)
    }
    const rotate = () => changeView(selectedScale, rotateViewerPage(rotation))
    const toggleSidebar = () => {
        if (sidebarTab !== undefined) {
            const element = viewport.current as ScrollViewport | null
            element?.focus({ preventScroll: true })
        }
        setSidebar((current) => ({ ...current, open: !current.open }))
    }
    const previousPage = () => goToPage(activePage - 1)
    const nextPage = () => goToPage(activePage + 1)
    const handleKeyboard = (event: KeyboardEvent<HTMLElement>) => {
        const native = event.nativeEvent as { readonly isComposing?: boolean }
        if (event.defaultPrevented || native.isComposing === true) return
        const target = event.target as unknown as {
            closest?(selector: string): unknown
        }
        if (
            target.closest?.('[data-rentnerpdf-viewer]') !== event.currentTarget
        )
            return

        const editing =
            target.closest?.(
                'input, textarea, select, [contenteditable]:not([contenteditable="false"])',
            ) != null
        const command = viewerCommand(event, tools, editing, searchIsOpen)
        if (
            command === undefined ||
            (command !== 'fullscreen' &&
                command !== 'closeSearch' &&
                pageCount === 0)
        )
            return
        const actions = {
            fullscreen: fullscreen.available ? fullscreen.toggle : undefined,
            sidebar: sidebarEnabled ? toggleSidebar : undefined,
            firstPage: () => goToPage(0),
            lastPage: () => goToPage(pageCount - 1),
            previousPage,
            nextPage,
            zoomOut,
            zoomIn,
            rotate,
            search: search.open,
            closeSearch,
            previousMatch: search.previous,
            nextMatch: search.next,
            download: files.download,
            print: files.print,
        }
        const action = actions[command]
        if (action === undefined) return
        event.preventDefault()
        if ((command === 'download' || command === 'print') && files.busy)
            return
        action()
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
            rotation,
            activePage,
            pageMode,
            theme,
            sidebarTab,
            sidebarEnabled,
            search: {
                ...search,
                close: closeSearch,
                isOpen: tools.search && searchIsOpen,
                matches: tools.search ? search.matches : [],
                active: tools.search ? search.active : undefined,
            },
            toolbar: tools,
            forms,
            filesBusy: files.busy,
            canFullscreen: fullscreen.available,
            isFullscreen: fullscreen.active,
        },
        handler: {
            handleScroll,
            handlePreviousPage: previousPage,
            handleNextPage: nextPage,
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
            handleZoomOut: zoomOut,
            handleZoomIn: zoomIn,
            handleRotate: rotate,
            handleDownload: files.download,
            handlePrint: files.print,
            handleFullscreen: fullscreen.toggle,
            handleToggleSidebar: toggleSidebar,
            handleSidebarTab: (tab) => setSidebar({ open: true, tab }),
            handlePageMode: (event) => {
                const field = event.currentTarget as unknown as {
                    readonly value: string
                }
                if (
                    (field.value === 'single' || field.value === 'spread') &&
                    field.value !== pageMode
                ) {
                    if (pageCount > 0)
                        changeView(selectedScale, rotation, field.value)
                    else setPageMode(field.value)
                }
            },
            handleTheme: (event) => {
                const field = event.currentTarget as unknown as {
                    readonly value: string
                }
                if (
                    field.value === 'auto' ||
                    field.value === 'light' ||
                    field.value === 'dark'
                )
                    setTheme(field.value)
            },
            handleKeyboard,
            goToPage,
            handleError,
        },
        refs: { viewport, viewer },
    }
}
