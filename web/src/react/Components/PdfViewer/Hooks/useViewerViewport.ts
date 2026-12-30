import {
    useCallback,
    useEffect,
    useLayoutEffect,
    useMemo,
    useRef,
    useState,
    type RefObject,
} from 'react'
import type { PdfPageSize } from '../../../../viewer/core.ts'
import { useLatest } from '../../../Hooks/useLatest.ts'
import type {
    PdfViewerPageMode,
    ScrollViewport,
    ViewerFit,
    ViewerLayout,
    ViewerPagePlacement,
    ViewerRotation,
} from '../Types/viewer.types.ts'
import {
    activeViewerPage,
    fitViewerScale,
    layoutViewerPages,
    pageInset,
    viewerAnchor,
    viewerFitLimit,
    viewerRow,
    viewerScrollHeight,
    visibleViewerPages,
} from '../viewer-layout.ts'
import { horizontalCenter } from '../viewer-scroll.ts'

const browser = globalThis as unknown as {
    readonly devicePixelRatio?: number
    readonly ResizeObserver?: new (callback: () => void) => {
        observe(element: ScrollViewport): void
        disconnect(): void
    }
    addEventListener?(
        event: 'resize',
        callback: () => void,
        options?: { readonly passive?: boolean },
    ): void
    removeEventListener?(event: 'resize', callback: () => void): void
    requestAnimationFrame?(callback: () => void): number
    cancelAnimationFrame?(id: number): void
}

/** Reports the scroll position after a change in size, once a frame. */
function observeSize(
    el: ScrollViewport,
    report: (scrollTop: number) => void,
): () => void {
    let raf: number | undefined
    function onResize() {
        if (!browser.requestAnimationFrame) {
            report(el.scrollTop)
            return
        }
        if (raf === undefined)
            raf = browser.requestAnimationFrame(() => {
                raf = undefined
                report(el.scrollTop)
            })
    }
    const observer = browser.ResizeObserver
        ? new browser.ResizeObserver(onResize)
        : undefined
    observer?.observe(el)
    browser.addEventListener?.('resize', onResize, { passive: true })
    return () => {
        if (raf !== undefined) browser.cancelAnimationFrame?.(raf)
        observer?.disconnect()
        browser.removeEventListener?.('resize', onResize)
    }
}

const emptyLayout: ViewerLayout = { pages: [], width: 0, height: 0 }

export function samePlacement(
    a: ViewerPagePlacement,
    b: ViewerPagePlacement,
): boolean {
    return (
        a.index === b.index &&
        a.top === b.top &&
        a.width === b.width &&
        a.height === b.height &&
        a.centerOffset === b.centerOffset &&
        a.scale === b.scale &&
        a.renderScale === b.renderScale
    )
}

export function useViewerViewport(
    viewport: RefObject<HTMLDivElement | null>,
    sizes: readonly PdfPageSize[] | undefined,
    session: object | undefined,
    selectedScale: number | undefined,
    fitted: ViewerFit | undefined,
    fittedPage: number,
    rotation: ViewerRotation,
    pageMode: PdfViewerPageMode,
    selectedPage: number | undefined,
    nextScroll: RefObject<
        { top: number; horizontalCenter: number } | undefined
    >,
) {
    const scrollTopRef = useRef(0)
    const [{ width, height, ratio }, setMetrics] = useState({
        width: 0,
        height: 0,
        ratio: 1,
    })
    const [settled, setSettled] = useState({ width: 0, height: 0 })
    const [anchor, setAnchor] = useState({ top: 0, activePage: 0, sig: '' })

    const isSettled =
        width === 0 || (settled.width === width && settled.height === height)
    if (!isSettled && (settled.width === 0 || selectedScale !== undefined))
        setSettled({ width, height })

    useEffect(() => {
        if (selectedScale !== undefined || isSettled) return
        const id = setTimeout(() => setSettled({ width, height }), 100)
        return () => clearTimeout(id)
    }, [width, height, isSettled, selectedScale])

    const row = viewerRow(sizes, fittedPage, pageMode)
    function fit(size: { readonly width: number; readonly height: number }) {
        return (
            selectedScale ??
            fitViewerScale(
                row[0],
                size.width,
                rotation,
                row[1],
                ratio,
                viewerFitLimit(fitted, size.height, rotation, row, ratio),
            )
        )
    }
    const scale = fit({ width, height })
    const rasterScale = settled.width === 0 ? scale : fit(settled)
    const layout = useMemo(
        () =>
            sizes === undefined
                ? emptyLayout
                : layoutViewerPages(sizes, scale, rotation, pageMode, ratio),
        [scale, sizes, rotation, pageMode, ratio],
    )
    const activePage = activeViewerPage(
        layout,
        anchor.top + pageInset,
        selectedPage,
    )
    const contentHeight = viewerScrollHeight(layout, height)
    const live = useLatest({ layout, scale, rasterScale, selectedPage })

    const geometry = useRef<{
        layout: ViewerLayout
        scale: number
        rotation: ViewerRotation
        session: object | undefined
    }>({ layout: emptyLayout, scale: 1, rotation: 0, session: undefined })

    const pages = useMemo(
        () =>
            visibleViewerPages(
                layout,
                anchor.top,
                height,
                scale,
                ratio,
                rasterScale,
            ),
        [layout, anchor.top, height, scale, ratio, rasterScale],
    )

    const syncScroll = useCallback(
        (forcedTop?: number) => {
            const el = viewport.current as ScrollViewport | null
            if (!el) return
            const top = forcedTop ?? el.scrollTop
            const next = {
                width: el.clientWidth,
                height: el.clientHeight,
                ratio: Math.max(1, Math.min(2, browser.devicePixelRatio ?? 1)),
            }
            scrollTopRef.current = top
            setMetrics((p) =>
                p.width === next.width &&
                p.height === next.height &&
                p.ratio === next.ratio
                    ? p
                    : next,
            )
            const cur = live.current
            const nextActive = activeViewerPage(
                cur.layout,
                top + pageInset,
                cur.selectedPage,
            )
            const vis = visibleViewerPages(
                cur.layout,
                top,
                next.height,
                cur.scale,
                next.ratio,
                cur.rasterScale,
            )
            const sig = vis.length
                ? `${vis[0]!.index}:${vis.at(-1)!.index}:${vis.length}:${vis[0]!.renderScale}`
                : ''
            setAnchor((p) =>
                forcedTop === undefined &&
                p.activePage === nextActive &&
                p.sig === sig
                    ? p
                    : { top, activePage: nextActive, sig },
            )
        },
        [viewport, live],
    )

    const handleScroll = useCallback(() => syncScroll(), [syncScroll])

    useLayoutEffect(() => {
        const prev = geometry.current
        if (prev.layout === layout && prev.session === session) return
        const el = viewport.current as ScrollViewport | null
        // Pages that changed their size or number keep the reader's place.
        if (
            el !== null &&
            session !== undefined &&
            prev.session === session &&
            prev.rotation === rotation &&
            !nextScroll.current
        ) {
            const top = viewerAnchor(
                prev.layout,
                layout,
                scrollTopRef.current,
                selectedPage,
                el.clientHeight,
            )
            if (top !== undefined)
                nextScroll.current = {
                    top,
                    horizontalCenter:
                        prev.scale === scale ? horizontalCenter(el) : 0.5,
                }
        }
        geometry.current = { layout, scale, rotation, session }
    }, [layout, scale, rotation, session, selectedPage, nextScroll, viewport])

    useLayoutEffect(() => {
        const el = viewport.current as ScrollViewport | null
        if (!el) return
        syncScroll()
        return observeSize(el, syncScroll)
    }, [viewport, syncScroll])

    useLayoutEffect(() => {
        const el = viewport.current as ScrollViewport | null
        const scroll = nextScroll.current
        if (!el || !scroll) return
        nextScroll.current = undefined
        el.scrollTop = scroll.top
        el.scrollLeft =
            scroll.horizontalCenter * el.scrollWidth - el.clientWidth / 2
        syncScroll(el.scrollTop)
    }, [layout, viewport, nextScroll, syncScroll])

    return {
        layout,
        scale,
        pages,
        activePage,
        contentHeight,
        ratio,
        geometry,
        handleScroll,
        syncScroll,
    }
}
