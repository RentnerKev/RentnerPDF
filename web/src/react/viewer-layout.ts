import type { PdfPageSize } from '../viewer/core.ts'
import type {
    ViewerLayout,
    ViewerPageLayout,
    ViewerPagePlacement,
} from './Types/viewer.ts'

export const pageInset = 20
const pageGap = pageInset
const minZoom = 0.25
const maxZoom = 4
const zoomStops = [minZoom, 0.5, 0.67, 0.8, 1, 1.25, 1.5, 2, 2.5, 3, maxZoom]
const maxCanvasEdge = 4096
const visiblePixelBudget = 12_000_000
const maxPagePixels = 6_000_000

export function normalizeViewerScale(scale: number): number {
    return Number.isFinite(scale)
        ? Math.min(maxZoom, Math.max(minZoom, scale))
        : 1
}

export function viewerZoomStops(scale: number): {
    readonly below: number | undefined
    readonly above: number | undefined
} {
    return {
        below: zoomStops.findLast((stop) => stop < scale),
        above: zoomStops.find((stop) => stop > scale),
    }
}

export function layoutViewerPages(
    sizes: readonly PdfPageSize[],
    scale: number,
): ViewerLayout {
    let top = pageInset
    let maxWidth = 0
    const pages = sizes.map(({ width, height }, index) => {
        const page = {
            index,
            top,
            width: width * scale,
            height: height * scale,
        }
        top += page.height + pageGap
        maxWidth = Math.max(maxWidth, page.width)
        return page
    })
    return {
        pages,
        width: maxWidth + 2 * pageInset,
        height: top - (pages.length === 0 ? 0 : pageGap) + pageInset,
    }
}

/** Finds the page at or just below a vertical position in the scroll track. */
export function viewerPageAt(
    pages: readonly ViewerPageLayout[],
    offset: number,
): number {
    let low = 0
    let high = pages.length
    while (low < high) {
        const middle = Math.floor((low + high) / 2)
        const page = pages[middle]
        if (page !== undefined && page.top + page.height <= offset) {
            low = middle + 1
        } else {
            high = middle
        }
    }
    return Math.max(0, Math.min(low, pages.length - 1))
}

export function viewerScrollHeight(
    layout: ViewerLayout,
    viewportHeight: number,
): number {
    const last = layout.pages.at(-1)
    if (last === undefined || last.index === 0) return layout.height
    // Let navigation align even the last page when it fits inside the viewport.
    return Math.max(layout.height, last.top - pageInset + viewportHeight)
}

export function visibleViewerPages(
    layout: ViewerLayout,
    scrollTop: number,
    viewportHeight: number,
    scale: number,
    ratio: number,
): ViewerPagePlacement[] {
    const first = viewerPageAt(layout.pages, scrollTop)
    const bottom = scrollTop + viewportHeight
    const visible: ViewerPageLayout[] = []
    for (let index = first; index < layout.pages.length; index += 1) {
        const page = layout.pages[index]
        if (page === undefined || (viewportHeight > 0 && page.top >= bottom))
            break
        visible.push(page)
        if (viewportHeight === 0) break
    }
    // Share the display budget across a bucket of visible pages so ordinary
    // scrolling keeps the backing scale of neighboring large canvases stable.
    const bucket = 2 ** Math.ceil(Math.log2(Math.max(1, visible.length)))
    const pixelLimit = Math.min(maxPagePixels, visiblePixelBudget / bucket)
    return visible.map((page) => {
        const width = page.width / scale
        const height = page.height / scale
        return {
            index: page.index,
            top: page.top,
            width: page.width,
            height: page.height,
            renderScale: Math.min(
                scale * ratio,
                Math.sqrt(pixelLimit / (width * height)),
                maxCanvasEdge / Math.max(width, height),
            ),
        }
    })
}
