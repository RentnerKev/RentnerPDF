import {
    useCallback,
    useLayoutEffect,
    useMemo,
    useRef,
    useState,
    type ChangeEvent,
    type KeyboardEvent,
} from 'react'
import type { PdfInitialView } from '../../../../viewer/core.ts'
import { xmlInvoiceDocument } from '../../../../viewer/internal-document.ts'
import type {
    PdfViewerLogicResult,
    PdfViewerPageMode,
    PdfViewerTheme,
    ScrollViewport,
    ViewerCommand,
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
} from '../viewer-commands.ts'
import { downloadName } from '../viewer-files.ts'
import {
    fitViewerScale,
    layoutViewerPages,
    normalizeViewerPage,
    rotateViewerPage,
    viewerDestination,
    viewerFitLimit,
    viewerRow,
    viewerZoomStops,
} from '../viewer-layout.ts'
import { scrollInto, scrollToPlace } from '../viewer-scroll.ts'
import { viewerParts } from '../viewer-styles.ts'
import { usePdfViewerAppearance } from './usePdfViewerAppearance.ts'
import { useRoomForPages } from './useRoomForPages.ts'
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
import { useViewerSidebarTab } from './useViewerSidebarTab.ts'
import { useViewerViewport } from './useViewerViewport.ts'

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
        initialPageMode,
        initialView: followsView = true,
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
    const { selectedScale, fit } = zoomChoice.state
    const { setOwnScale } = zoomChoice.setter
    const [pageEntry, setPageEntry] = useState<string>()
    const [selectedPage, setSelectedPage] = useState<number>()
    const [rotation, setRotation] = useState<ViewerRotation>(0)
    const [pageMode, setPageMode] = useState<PdfViewerPageMode>(
        initialPageMode ?? 'single',
    )
    const [theme, setTheme] = useState<PdfViewerTheme>(initialTheme)
    const [prevInitialTheme, setPrevInitialTheme] =
        useState<PdfViewerTheme>(initialTheme)
    if (prevInitialTheme !== initialTheme) {
        setPrevInitialTheme(initialTheme)
        setTheme(initialTheme)
    }
    const opened = document.status === 'ready' ? document : undefined
    const pdf = opened?.document
    const sizes = opened?.sizes
    const session = opened?.session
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
        !pdf?.isEncrypted
    const canReadInvoice =
        props.tools.Invoice !== undefined &&
        (tools.invoice || sidebar === 'invoice')
    const {
        state: { tab: sidebarTab, isShown: isSidebarShown },
        handler: { showTab, makeWay, followTab, closeAsked, toggle: toggleTab },
    } = useViewerSidebarTab(
        sidebar,
        {
            export: !canExportPages,
            comments: !canAnnotate,
            invoice: !canReadInvoice,
        },
        tools.sidebar,
        cover,
    )

    const [prevSession, setPrevSession] = useState<object>()
    const [view, setView] = useState<PdfInitialView>()
    /** The page that the document opened at, counted from 1. */
    const [firstPage, setFirstPage] = useState(1)
    if (prevSession !== session) {
        setPrevSession(session)
        setPageEntry(undefined)
        setSelectedPage(undefined)
        setRotation(0)
        const nextView = followsView ? pdf?.initialView : undefined
        // What one document asked for does not stay for the next one, but what
        // the reader chose does.
        if (session !== undefined) {
            setView(nextView)
            setFirstPage(props.page ?? nextView?.page ?? 1)
            if (nextView?.zoom ?? view?.zoom)
                zoomChoice.handler.followZoom(nextView?.zoom)
            if (nextView?.layout ?? view?.layout)
                setPageMode(
                    initialPageMode ??
                        (nextView?.layout?.startsWith('spread')
                            ? 'spread'
                            : 'single'),
                )
            if (nextView?.sidebar ?? view?.sidebar) followTab(nextView?.sidebar)
        }
    }
    // Without a wish for the zoom, the first page fits, as always.
    const fittedPage =
        fit === undefined
            ? 0
            : normalizeViewerPage(firstPage, sizes?.length ?? 1) - 1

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
        fit,
        fittedPage,
        rotation,
        pageMode,
        selectedPage,
        nextScroll,
    )
    const pageCount = layout.pages.length
    const percent = Math.round(scale * 100)
    const zoom = viewerZoomStops(scale)

    const goToPage = useCallback<ViewerPageNavigation>(
        (index, top, left) => {
            const current = geometry.current
            const page = current.layout.pages[index]
            const element = viewport.current as ScrollViewport | null
            if (element === null || page === undefined) return
            scrollToPlace(
                element,
                page,
                viewerDestination(
                    page,
                    current.scale,
                    current.rotation,
                    top,
                    left,
                ),
            )
            setPageEntry(undefined)
            setSelectedPage(index)
            syncScroll(element.scrollTop)
            makeWay()
        },
        [geometry, syncScroll, makeWay],
    )
    const focusPages = useCallback(() => {
        const element = viewport.current as ScrollViewport | null
        ;(cover.current?.() ?? element)?.focus({ preventScroll: true })
    }, [])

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
    const added = useViewerAnnotations({
        tools: props.tools.annotations,
        pdf,
        session,
        viewer,
        rotation,
        activePage,
        activeMatch: isSearchable ? search.active : undefined,
        goToPage,
        openList: () => showTab('comments'),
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
    useViewerPageControl(
        props,
        session,
        pageCount,
        activePage,
        goToPage,
        firstPage,
    )
    useRoomForPages(viewer, view?.sidebar && view, closeAsked)

    function changeView(
        nextSelectedScale: number | undefined,
        nextRotation: ViewerRotation,
        nextPageMode = pageMode,
    ) {
        const element = viewport.current as ScrollViewport | null
        const page = layout.pages[activePage]
        if (sizes === undefined || element === null || page === undefined)
            return
        const row = viewerRow(sizes, fittedPage, nextPageMode)
        const nextScale =
            nextSelectedScale ??
            fitViewerScale(
                row[0],
                element.clientWidth,
                nextRotation,
                row[1],
                ratio,
                viewerFitLimit(
                    fit,
                    element.clientHeight,
                    nextRotation,
                    row,
                    ratio,
                ),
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
        nextScroll.current = scrollInto(
            target,
            element,
            page,
            nextPage,
            rotation !== nextRotation,
            arrangementChanged,
        )
        syncScroll(nextScroll.current.top)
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
        toggleTab()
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
            ...(!isSearchable && {
                isOpen: false,
                matches: emptyMatches,
                matchesByPage: emptyMatchesByPage,
                active: undefined,
            }),
        }),
        [search, closeSearch, isSearchable],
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
            handleSidebarTab: showTab,
            handlePageMode,
            handleTheme,
            handleKeyboard,
            goToPage,
            handleError,
        },
        refs: { viewport, viewer, cover },
    }
}
