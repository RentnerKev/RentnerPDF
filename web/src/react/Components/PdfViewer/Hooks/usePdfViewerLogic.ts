import {
    useCallback,
    useLayoutEffect,
    useMemo,
    useRef,
    useState,
    type ChangeEvent,
    type KeyboardEvent,
} from 'react'
import { xmlInvoiceDocument } from '../../../../viewer/document.ts'
import type {
    PdfViewerLogicResult,
    PdfViewerPageMode,
    PdfViewerSidebarTab,
    PdfViewerTheme,
    ViewerCover,
    ViewerPageNavigation,
    ViewerRotation,
    ViewerShellProps,
} from '../Types/viewer.types.ts'
import {
    isComposing,
    targetValue,
    viewerCommand,
    viewerToolbarOptions,
    xmlToolbarOptions,
    type ViewerCommand,
} from '../viewer-commands.ts'
import { downloadName } from '../viewer-files.ts'
import {
    fitViewerScale,
    layoutViewerPages,
    pageInset,
    rotateViewerPage,
    viewerDestination,
    viewerPageProgress,
    viewerScrollHeight,
    viewerZoomStops,
} from '../viewer-layout.ts'
import { viewerParts } from '../viewer-styles.ts'
import { usePdfViewerAppearance } from './usePdfViewerAppearance.ts'
import { useViewerAnnotations } from './useViewerAnnotations.ts'
import { useViewerArrangement } from './useViewerArrangement.ts'
import { useViewerFiles } from './useViewerFiles.ts'
import { useViewerForms } from './useViewerForms.ts'
import { useViewerFullscreen } from './useViewerFullscreen.ts'
import { useViewerPageControl } from './useViewerPageControl.ts'
import { useViewerScale } from './useViewerScale.ts'
import {
    emptyMatches,
    emptyMatchesByPage,
    useViewerSearch,
} from './useViewerSearch.ts'
import { useViewerViewport, type ScrollViewport } from './useViewerViewport.ts'

export function usePdfViewerLogic(
    props: ViewerShellProps,
): PdfViewerLogicResult {
    const {
        document,
        source,
        onError: handleError,
        scale: appScale,
        onScaleChange,
        searchQuery,
        toolbar,
        fileName,
        sidebar,
        initialPageMode = 'single',
        onFormChange,
        formFonts,
        onAnnotationsChange,
        className,
        tooltip,
    } = props
    const {
        classNames,
        theme: initialTheme = 'auto',
        unstyled = false,
        language,
    } = usePdfViewerAppearance(props)
    const part = useMemo(
        () => viewerParts(classNames, className, tooltip, language),
        [classNames, className, tooltip, language],
    )
    const { text } = part
    const viewer = useRef<HTMLElement>(null)
    const viewport = useRef<HTMLDivElement>(null)
    const cover: ViewerCover = useRef(undefined)
    const nextScroll = useRef<{ top: number; horizontalCenter: number }>(
        undefined,
    )
    const zoomChoice = useViewerScale(props)
    const { selectedScale, fitLimit } = zoomChoice.state
    const { setOwnScale } = zoomChoice.setter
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
        /** The tab covers the pages and made way for them, without closing. */
        isAside?: boolean
    }>(() =>
        typeof sidebar === 'string'
            ? { open: true, tab: sidebar }
            : { open: false, tab: 'thumbnails' },
    )
    const xmlFile = document.status === 'xml' ? document.file : undefined
    const isXml = xmlFile !== undefined
    const tools = useMemo(() => {
        const options = viewerToolbarOptions(toolbar)
        return isXml ? xmlToolbarOptions(options) : options
    }, [toolbar, isXml])
    const xmlName = isXml ? downloadName(source, fileName, '.xml') : ''
    const xmlDocument = useMemo(
        () => xmlFile && xmlInvoiceDocument(xmlFile, xmlName),
        [xmlFile, xmlName],
    )
    const sidebarEnabled = sidebar !== false
    const canExportPages = tools.exportPages && props.tools.Export !== undefined
    const canAnnotate =
        tools.annotations &&
        props.tools.annotations !== undefined &&
        sidebarEnabled &&
        !(document.status === 'ready' && document.document.isEncrypted)
    const canReadInvoice =
        props.tools.Invoice !== undefined &&
        (tools.invoice || sidebar === 'invoice')
    const openTab =
        (sidebarState.tab === 'export' && !canExportPages) ||
        (sidebarState.tab === 'comments' && !canAnnotate) ||
        (sidebarState.tab === 'invoice' && !canReadInvoice)
            ? 'thumbnails'
            : sidebarState.tab
    const sidebarTab = sidebarEnabled && sidebarState.open ? openTab : undefined
    const isSidebarShown = sidebarTab !== undefined && !sidebarState.isAside

    const sizes = document.status === 'ready' ? document.sizes : undefined
    const session = document.status === 'ready' ? document.session : undefined
    const [prevSession, setPrevSession] = useState(session)
    if (prevSession !== session) {
        setPrevSession(session)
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
        session,
        selectedScale,
        fitLimit,
        rotation,
        pageMode,
        selectedPage,
        nextScroll,
    )
    const pageCount = layout.pages.length
    const percent = Math.round(scale * 100)
    const zoom = viewerZoomStops(scale)

    const canToggleSidebar = tools.sidebar
    const goToPage = useCallback<ViewerPageNavigation>(
        (index, top, left) => {
            const current = geometry.current
            const page = current.layout.pages[index]
            const element = viewport.current as ScrollViewport | null
            if (element === null || page === undefined) return
            const point = viewerDestination(
                page,
                current.scale,
                current.rotation,
                top,
                left,
            )
            const offset = Math.min(
                point.top ?? 0,
                Math.max(0, page.height - 1),
            )
            const nextTop = page.top - pageInset + offset
            element.scrollTop = nextTop

            const center = element.scrollWidth / 2 + page.centerOffset
            const pageLeft = center - page.width / 2
            const targetLeft =
                point.left === undefined ? center : pageLeft + point.left
            const visibleLeft = element.scrollLeft
            const visibleRight = visibleLeft + element.clientWidth
            const visibleWidth =
                Math.min(visibleRight, pageLeft + page.width) -
                Math.max(visibleLeft, pageLeft)
            const horizontalJump =
                point.left === undefined
                    ? visibleWidth <
                      Math.min(page.width, element.clientWidth) / 2
                    : targetLeft < visibleLeft + pageInset ||
                      targetLeft > visibleRight - pageInset
            if (horizontalJump)
                element.scrollLeft = targetLeft - element.clientWidth / 2
            setPageEntry(undefined)
            setSelectedPage(index)
            syncScroll(element.scrollTop)
            // A tab that covers the pages makes way for the one to show.
            if (cover.current?.())
                setSidebar(({ tab }) => ({
                    open: true,
                    // Without the button, only another tab leads back.
                    tab: canToggleSidebar ? tab : 'thumbnails',
                    isAside: canToggleSidebar,
                }))
        },
        [geometry, syncScroll, canToggleSidebar],
    )
    const focusPages = useCallback(() => {
        const element = viewport.current as ScrollViewport | null
        ;(cover.current?.() ?? element)?.focus({ preventScroll: true })
    }, [])

    const pdf = document.status === 'ready' ? document.document : undefined
    // An app with its own search field can hide the built-in one.
    const isSearchable = tools.search || searchQuery !== undefined
    const search = useViewerSearch(
        isSearchable ? pdf : undefined,
        session,
        goToPage,
        handleError,
        props,
        text,
    )
    const forms = useViewerForms(pdf, session, onFormChange)
    const handleSidebarTab = useCallback(
        (tab: PdfViewerSidebarTab) => setSidebar({ open: true, tab }),
        [],
    )
    const added = useViewerAnnotations({
        tools: props.tools.annotations,
        pdf,
        session,
        viewer,
        rotation,
        activePage,
        activeMatch: isSearchable ? search.active : undefined,
        goToPage,
        openList: () => handleSidebarTab('comments'),
        onError: handleError,
        onAnnotationsChange,
    })
    // Without its tab, the viewer does not wait for the place of a comment.
    const isPlacing = added.state.isPlacing && sidebarTab === 'comments'
    const annotations = useMemo(
        () => ({ ...added, state: { ...added.state, isPlacing } }),
        [added, isPlacing],
    )
    const files = useViewerFiles(
        pdf,
        session,
        source,
        handleError,
        fileName,
        forms,
        formFonts,
        annotations.state.items,
        text('printFrame', 'PDF print preview'),
    )
    const arrangement = useViewerArrangement(session, pageCount)
    const fullscreen = useViewerFullscreen(viewer, handleError)
    const { close: resetSearch, isOpen: searchIsOpen } = search
    const closeSearch = useCallback(() => {
        resetSearch()
        focusPages()
    }, [resetSearch, focusPages])

    useLayoutEffect(() => {
        if (!isSearchable && searchIsOpen) resetSearch()
    }, [resetSearch, searchIsOpen, isSearchable])

    useLayoutEffect(() => {
        const element = viewport.current as ScrollViewport | null
        if (element === null) return
        nextScroll.current = undefined
        element.scrollTop = 0
        element.scrollLeft = (element.scrollWidth - element.clientWidth) / 2
        syncScroll(0)
    }, [session, syncScroll])
    // Moves after the scroll position of the last document is gone.
    useViewerPageControl(props, session, pageCount, activePage, goToPage)

    function changeView(
        nextSelectedScale: number | undefined,
        nextRotation: ViewerRotation,
        nextPageMode = pageMode,
    ) {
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
                ratio,
                fitLimit,
            )
        const target = layoutViewerPages(
            sizes,
            nextScale,
            nextRotation,
            nextPageMode,
            ratio,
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
        setOwnScale(nextSelectedScale)
        setRotation(nextRotation)
        setPageMode(nextPageMode)
        if (arrangementChanged) setSelectedPage(activePage)
    }

    function commitPage() {
        if (pageEntry === undefined) return
        const parsed = Number(pageEntry)
        if (/^\d+$/.test(pageEntry.trim()) && Number.isSafeInteger(parsed))
            goToPage(Math.min(pageCount, Math.max(1, parsed)) - 1)
        setPageEntry(undefined)
    }

    function zoomTo(nextScale: number | undefined) {
        if (nextScale === undefined) return
        if (appScale === undefined) changeView(nextScale, rotation)
        onScaleChange?.(nextScale)
    }
    function zoomOut() {
        zoomTo(zoom.below)
    }
    function zoomIn() {
        zoomTo(zoom.above)
    }
    function rotate() {
        changeView(selectedScale, rotateViewerPage(rotation))
    }
    function toggleSidebar() {
        if (isSidebarShown) focusPages()
        setSidebar(({ tab }) => ({ open: !isSidebarShown, tab }))
    }
    function previousPage() {
        goToPage(activePage - 1)
    }
    function nextPage() {
        goToPage(activePage + 1)
    }
    function handlePageEntry(event: ChangeEvent<HTMLInputElement>) {
        setPageEntry(targetValue(event))
    }
    function handlePageKey(event: KeyboardEvent<HTMLInputElement>) {
        if (isComposing(event)) return
        if (event.key === 'Enter') {
            event.preventDefault()
            commitPage()
        } else if (event.key === 'Escape' && pageEntry !== undefined) {
            event.preventDefault()
            setPageEntry(undefined)
        }
    }
    function handlePageMode(value: string) {
        if ((value === 'single' || value === 'spread') && value !== pageMode) {
            if (pageCount > 0) changeView(selectedScale, rotation, value)
            else setPageMode(value)
        }
    }
    function handleTheme(value: string) {
        if (value === 'auto' || value === 'light' || value === 'dark')
            setTheme(value)
    }

    function handleKeyboard(event: KeyboardEvent<HTMLElement>) {
        if (event.defaultPrevented || isComposing(event)) return
        const target = event.target as unknown as {
            closest?(selector: string): unknown
        }
        if (
            target.closest?.('[data-rentnerpdf-viewer]') !== event.currentTarget
        )
            return

        const editing =
            target.closest?.(
                'input, textarea, select, [role="combobox"], [role="listbox"], [contenteditable]:not([contenteditable="false"])',
            ) != null
        if (event.key === 'Escape' && isPlacing) {
            event.preventDefault()
            annotations.handler.handleCancel()
            return
        }
        const command = viewerCommand(
            event,
            { ...tools, annotations: canAnnotate },
            editing,
            searchIsOpen,
        )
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
            highlight: annotations.handler.handleHighlight,
            comment: annotations.handler.handleComment,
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
            isOpen: isSearchable && searchIsOpen,
            matches: isSearchable ? search.matches : emptyMatches,
            matchesByPage: isSearchable
                ? search.matchesByPage
                : emptyMatchesByPage,
            active: isSearchable ? search.active : undefined,
        }),
        [search, closeSearch, isSearchable, searchIsOpen],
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
            zoomLabel: text('percent', `${percent}%`, percent),
            canZoomOut: pageCount > 0 && zoom.below !== undefined,
            canZoomIn: pageCount > 0 && zoom.above !== undefined,
            rotation,
            ratio,
            activePage,
            pageMode,
            theme,
            sidebarTab,
            isSidebarShown,
            sidebarEnabled,
            canExportPages,
            exportPages: arrangement.pages,
            canAnnotate,
            canReadInvoice,
            xmlDocument,
            annotations,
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
            handleArrange: arrangement.arrange,
            handleExportPages: files.exportPages,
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
        refs: { viewport, viewer, cover },
    }
}
