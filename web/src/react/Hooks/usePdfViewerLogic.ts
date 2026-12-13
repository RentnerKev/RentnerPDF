import {
    useCallback,
    useLayoutEffect,
    useMemo,
    useRef,
    useState,
    type ChangeEvent,
    type KeyboardEvent,
} from 'react'
import type {
    PdfViewerLogicResult,
    PdfViewerPageMode,
    PdfViewerProps,
    PdfViewerSidebarTab,
    PdfViewerTheme,
    ViewerPageNavigation,
    ViewerRotation,
} from '../Types/viewer.ts'
import {
    viewerCommand,
    viewerToolbarOptions,
    type ViewerCommand,
} from '../viewer-commands.ts'
import {
    fitViewerScale,
    layoutViewerPages,
    normalizeViewerScale,
    pageInset,
    rotateViewerPage,
    viewerDestination,
    viewerPageProgress,
    viewerScrollHeight,
    viewerZoomStops,
} from '../viewer-layout.ts'
import { viewerParts } from '../viewer-styles.ts'
import { usePdfViewerAppearance } from './usePdfViewerAppearance.ts'
import { usePdfViewerDocument } from './usePdfViewerDocument.ts'
import { useViewerFiles } from './useViewerFiles.ts'
import { useViewerForms } from './useViewerForms.ts'
import { useViewerFullscreen } from './useViewerFullscreen.ts'
import {
    emptyMatches,
    emptyMatchesByPage,
    useViewerSearch,
} from './useViewerSearch.ts'
import { useViewerViewport, type ScrollViewport } from './useViewerViewport.ts'

const targetValue = (event: { currentTarget: unknown }) =>
    (event.currentTarget as { readonly value: string }).value

export function usePdfViewerLogic(props: PdfViewerProps): PdfViewerLogicResult {
    const {
        source,
        assetBaseUrl,
        onError,
        initialScale,
        toolbar,
        fileName,
        sidebar,
        initialPageMode = 'single',
        password,
        onProgress,
        rangeRequests,
        onFormChange,
        className,
    } = props
    const {
        classNames,
        theme: initialTheme = 'auto',
        unstyled = false,
    } = usePdfViewerAppearance(props)
    const part = useMemo(
        () => viewerParts(classNames, className),
        [classNames, className],
    )
    const viewer = useRef<HTMLElement>(null)
    const viewport = useRef<HTMLDivElement>(null)
    const reportError = useRef(onError)
    const nextScroll = useRef<{ top: number; horizontalCenter: number }>(
        undefined,
    )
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
    const [prevInitialTheme, setPrevInitialTheme] =
        useState<PdfViewerTheme>(initialTheme)
    if (prevInitialTheme !== initialTheme) {
        setPrevInitialTheme(initialTheme)
        setTheme(initialTheme)
    }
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
    const [prevSizes, setPrevSizes] = useState(sizes)
    if (prevSizes !== sizes) {
        setPrevSizes(sizes)
        if (pageEntry !== undefined) setPageEntry(undefined)
        if (selectedPage !== undefined) setSelectedPage(undefined)
        if (rotation !== 0) setRotation(0)
    }

    const {
        layout,
        scale,
        pages,
        activePage,
        contentHeight,
        ratio,
        geometry,
        handleScroll,
        syncScroll,
    } = useViewerViewport(
        viewport,
        sizes,
        selectedScale,
        rotation,
        pageMode,
        selectedPage,
        nextScroll,
    )
    const pageCount = layout.pages.length
    const zoom = viewerZoomStops(scale)
    const tools = useMemo(() => viewerToolbarOptions(toolbar), [toolbar])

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
            const nextTop = page.top - pageInset + offset
            element.scrollTop = nextTop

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
            syncScroll(nextTop)
        },
        [geometry, syncScroll],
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
    const closeSearch = useCallback(() => {
        resetSearch()
        const element = viewport.current as ScrollViewport | null
        element?.focus({ preventScroll: true })
    }, [resetSearch])

    useLayoutEffect(() => {
        if (!tools.search && searchIsOpen) resetSearch()
    }, [resetSearch, searchIsOpen, tools.search])

    useLayoutEffect(() => {
        const element = viewport.current as ScrollViewport | null
        if (element === null) return
        nextScroll.current = undefined
        element.scrollTop = 0
        element.scrollLeft = (element.scrollWidth - element.clientWidth) / 2
        syncScroll(0)
    }, [sizes, syncScroll])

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
        syncScroll(top)
        setScale(nextSelectedScale)
        setRotation(nextRotation)
        setPageMode(nextPageMode)
        if (arrangementChanged) setSelectedPage(activePage)
    }

    const commitPage = () => {
        if (pageEntry === undefined) return
        const parsed = Number(pageEntry)
        if (/^\d+$/.test(pageEntry.trim()) && Number.isSafeInteger(parsed))
            goToPage(Math.min(pageCount, Math.max(1, parsed)) - 1)
        setPageEntry(undefined)
    }

    const zoomOut = () => {
        if (zoom.below !== undefined) changeView(zoom.below, rotation)
    }
    const zoomIn = () => {
        if (zoom.above !== undefined) changeView(zoom.above, rotation)
    }
    const rotate = () => changeView(selectedScale, rotateViewerPage(rotation))
    const toggleSidebar = () => {
        if (sidebarTab !== undefined)
            (viewport.current as ScrollViewport | null)?.focus({
                preventScroll: true,
            })
        setSidebar((current) => ({ ...current, open: !current.open }))
    }
    const handleSidebarTab = useCallback(
        (tab: PdfViewerSidebarTab) => setSidebar({ open: true, tab }),
        [],
    )
    const previousPage = () => goToPage(activePage - 1)
    const nextPage = () => goToPage(activePage + 1)
    const handlePageEntry = (event: ChangeEvent<HTMLInputElement>) =>
        setPageEntry(targetValue(event))
    const handlePageKey = (event: KeyboardEvent<HTMLInputElement>) => {
        if (event.key === 'Enter') {
            event.preventDefault()
            commitPage()
        } else if (event.key === 'Escape' && pageEntry !== undefined) {
            event.preventDefault()
            setPageEntry(undefined)
        }
    }
    const handlePageMode = (event: ChangeEvent<HTMLSelectElement>) => {
        const value = targetValue(event)
        if ((value === 'single' || value === 'spread') && value !== pageMode) {
            if (pageCount > 0) changeView(selectedScale, rotation, value)
            else setPageMode(value)
        }
    }
    const handleTheme = (event: ChangeEvent<HTMLSelectElement>) => {
        const value = targetValue(event)
        if (value === 'auto' || value === 'light' || value === 'dark')
            setTheme(value)
    }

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
        const actions: Record<ViewerCommand, (() => void) | undefined> = {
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
        if (!action) return
        event.preventDefault()
        if ((command === 'download' || command === 'print') && files.busy)
            return
        action()
    }

    const exposedSearch = useMemo(
        () => ({
            ...search,
            close: closeSearch,
            isOpen: tools.search && searchIsOpen,
            matches: tools.search ? search.matches : emptyMatches,
            matchesByPage: tools.search
                ? search.matchesByPage
                : emptyMatchesByPage,
            active: tools.search ? search.active : undefined,
        }),
        [search, closeSearch, tools.search, searchIsOpen],
    )

    return {
        state: {
            part,
            unstyled,
            document,
            pages,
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
            ratio,
            activePage,
            pageMode,
            theme,
            sidebarTab,
            sidebarEnabled,
            search: exposedSearch,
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
            handlePageEntry,
            handlePageCommit: commitPage,
            handlePageKey,
            handleZoomOut: zoomOut,
            handleZoomIn: zoomIn,
            handleRotate: rotate,
            handleDownload: files.download,
            handlePrint: files.print,
            handleFullscreen: fullscreen.toggle,
            handleToggleSidebar: toggleSidebar,
            handleSidebarTab,
            handlePageMode,
            handleTheme,
            handleKeyboard,
            goToPage,
            handleError,
        },
        refs: { viewport, viewer },
    }
}
