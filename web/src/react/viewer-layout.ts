import type { PdfPageSize } from '../viewer/core.ts'
import type {
    PdfViewerPageMode,
    ViewerLayout,
    ViewerPageLayout,
    ViewerPagePlacement,
    ViewerRotation,
} from './Types/viewer.ts'

export const pageInset = 20
const pageGap = pageInset
const minZoom = 0.25
const maxZoom = 4
const zoomStops = [minZoom, 0.5, 0.67, 0.8, 1, 1.25, 1.5, 2, 2.5, 3, maxZoom]
const maxCanvasEdge = 4096
const visiblePixelBudget = 12_000_000
const maxPagePixels = 6_000_000
export const thumbnailRowHeight = 136

export function visibleThumbnailRange(
    count: number,
    scrollTop: number,
    height: number,
): readonly [first: number, end: number] {
    if (height <= 0) return [0, 0]
    const top = Math.max(0, scrollTop)
    return [
        Math.min(count, Math.max(0, Math.floor(top / thumbnailRowHeight) - 1)),
        Math.min(count, Math.ceil((top + height) / thumbnailRowHeight) + 1),
    ]
}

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
    rotation: ViewerRotation = 0,
    mode: PdfViewerPageMode = 'single',
): ViewerLayout {
    let top = pageInset
    let maxWidth = 0
    const swap = rotation === 90 || rotation === 270
    const pages: ViewerPageLayout[] = []
    for (let index = 0; index < sizes.length; index += 1) {
        const first = sizes[index]
        if (first === undefined) break
        const second = mode === 'spread' ? sizes[index + 1] : undefined
        const width = (swap ? first.height : first.width) * scale
        const height = (swap ? first.width : first.height) * scale
        const rowStart = index
        if (second === undefined) {
            pages.push({
                index,
                top,
                width,
                height,
                centerOffset: 0,
                rowHeight: height,
                rowStart,
            })
            maxWidth = Math.max(maxWidth, width)
            top += height + pageGap
        } else {
            const secondWidth = (swap ? second.height : second.width) * scale
            const secondHeight = (swap ? second.width : second.height) * scale
            const rowHeight = Math.max(height, secondHeight)
            pages.push(
                {
                    index,
                    top,
                    width,
                    height,
                    centerOffset: -(secondWidth + pageGap) / 2,
                    rowHeight,
                    rowStart,
                },
                {
                    index: index + 1,
                    top,
                    width: secondWidth,
                    height: secondHeight,
                    centerOffset: (width + pageGap) / 2,
                    rowHeight,
                    rowStart,
                },
            )
            maxWidth = Math.max(maxWidth, width + secondWidth + pageGap)
            top += rowHeight + pageGap
            index += 1
        }
    }
    return {
        pages,
        width: maxWidth + 2 * pageInset,
        height: top - (pages.length === 0 ? 0 : pageGap) + pageInset,
    }
}

export function fitViewerScale(
    size: PdfPageSize | undefined,
    width: number,
    rotation: ViewerRotation,
    second?: PdfPageSize,
): number {
    if (size === undefined || width <= 0) return 1
    const swap = rotation === 90 || rotation === 270
    const pageWidth =
        (swap ? size.height : size.width) +
        (second === undefined ? 0 : swap ? second.height : second.width)
    const inset = 2 * pageInset + (second === undefined ? 0 : pageGap)
    return normalizeViewerScale(Math.min(1, (width - inset) / pageWidth))
}

export function rotateViewerPage(rotation: ViewerRotation): ViewerRotation {
    switch (rotation) {
        case 0:
            return 90
        case 90:
            return 180
        case 180:
            return 270
        case 270:
            return 0
    }
}

export function viewerPageProgress(
    page: ViewerPageLayout,
    scrollTop: number,
): number {
    return Math.max(
        0,
        Math.min(1, (scrollTop + pageInset - page.top) / page.height),
    )
}

/** Maps an unrotated PDF point to CSS pixels in the rotated sheet. */
export function viewerDestination(
    page: ViewerPageLayout,
    scale: number,
    rotation: ViewerRotation,
    top: number,
    left: number,
): { readonly top: number; readonly left: number } {
    const swap = rotation === 90 || rotation === 270
    const width = swap ? page.height : page.width
    const height = swap ? page.width : page.height
    const x = Number.isFinite(left)
        ? Math.min(width, Math.max(0, left * scale))
        : 0
    const y = Number.isFinite(top)
        ? Math.min(height, Math.max(0, top * scale))
        : 0
    switch (rotation) {
        case 0:
            return { left: x, top: y }
        case 90:
            return { left: height - y, top: x }
        case 180:
            return { left: width - x, top: height - y }
        case 270:
            return { left: y, top: width - x }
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
        if (page !== undefined && page.top + page.rowHeight <= offset) {
            low = middle + 1
        } else {
            high = middle
        }
    }
    return pages[Math.min(low, pages.length - 1)]?.rowStart ?? 0
}

export function activeViewerPage(
    layout: ViewerLayout,
    offset: number,
    preferred?: number,
): number {
    const first = viewerPageAt(layout.pages, offset)
    const selected =
        preferred === undefined ? undefined : layout.pages[preferred]
    if (selected?.rowStart === first && offset < selected.top + selected.height)
        return selected.index

    const page = layout.pages[first]
    const partner = layout.pages[first + 1]
    return page !== undefined &&
        offset >= page.top + page.height &&
        partner?.rowStart === first
        ? partner.index
        : first
}

export function viewerScrollHeight(
    layout: ViewerLayout,
    viewportHeight: number,
): number {
    const last = layout.pages.at(-1)
    if (last === undefined || last.rowStart === 0) return layout.height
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
        if (page.top + page.height > scrollTop) visible.push(page)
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
            centerOffset: page.centerOffset,
            rowHeight: page.rowHeight,
            rowStart: page.rowStart,
            renderScale: Math.min(
                scale * ratio,
                Math.sqrt(pixelLimit / (width * height)),
                maxCanvasEdge / Math.max(width, height),
            ),
        }
    })
}
