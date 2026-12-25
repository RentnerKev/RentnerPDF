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
import type {
    PdfViewerPageMode,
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
    viewerScrollHeight,
    visibleViewerPages,
} from '../viewer-layout.ts'

export interface ScrollViewport {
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
    fitLimit: number,
    rotation: ViewerRotation,
    pageMode: PdfViewerPageMode,
    selectedPage: number | undefined,
    nextScroll: RefObject<
        { top: number; horizontalCenter: number } | undefined
    >,
) {
    const scrollTopRef = useRef(0)
    const [metrics, setMetrics] = useState({ width: 0, height: 0, ratio: 1 })
    const [settledWidth, setSettledWidth] = useState(0)
    const [anchor, setAnchor] = useState({ top: 0, activePage: 0, sig: '' })

    if (
        metrics.width > 0 &&
        (settledWidth === 0 || selectedScale !== undefined) &&
        settledWidth !== metrics.width
    )
        setSettledWidth(metrics.width)

    useEffect(() => {
        if (
            selectedScale !== undefined ||
            !metrics.width ||
            metrics.width === settledWidth
        )
            return
        const id = setTimeout(() => setSettledWidth(metrics.width), 100)
        return () => clearTimeout(id)
    }, [metrics.width, settledWidth, selectedScale])

    function fit(w: number) {
        return (
            selectedScale ??
            fitViewerScale(
                sizes?.[0],
                w,
                rotation,
                pageMode === 'spread' ? sizes?.[1] : undefined,
                metrics.ratio,
                fitLimit,
            )
        )
    }
    const scale = fit(metrics.width)
    const rasterScale = fit(settledWidth || metrics.width)
    const layout = useMemo(
        () =>
            sizes === undefined
                ? emptyLayout
                : layoutViewerPages(
                      sizes,
                      scale,
                      rotation,
                      pageMode,
                      metrics.ratio,
                  ),
        [scale, sizes, rotation, pageMode, metrics.ratio],
    )
    const activePage = activeViewerPage(
        layout,
        anchor.top + pageInset,
        selectedPage,
    )
    const contentHeight = viewerScrollHeight(layout, metrics.height)
    const live = useRef({
        layout,
        scale,
        rasterScale,
        selectedPage,
    })
    useLayoutEffect(() => {
        live.current = { layout, scale, rasterScale, selectedPage }
    }, [layout, scale, rasterScale, selectedPage])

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
                metrics.height,
                scale,
                metrics.ratio,
                rasterScale,
            ),
        [layout, anchor.top, metrics.height, scale, metrics.ratio, rasterScale],
    )

    const syncScroll = useCallback(
        (forcedTop?: number) => {
            const el = viewport.current as ScrollViewport | null
            if (!el) return
            const top = forcedTop ?? el.scrollTop
            const width = el.clientWidth
            const height = el.clientHeight
            const ratio = Math.max(
                1,
                Math.min(2, browser.devicePixelRatio ?? 1),
            )
            scrollTopRef.current = top
            setMetrics((p) =>
                p.width === width && p.height === height && p.ratio === ratio
                    ? p
                    : { width, height, ratio },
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
                height,
                cur.scale,
                ratio,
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
        [viewport],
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
                        prev.scale === scale
                            ? (el.scrollLeft + el.clientWidth / 2) /
                              Math.max(1, el.scrollWidth)
                            : 0.5,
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
        ratio: metrics.ratio,
        geometry,
        handleScroll,
        syncScroll,
    }
}
