import type { PdfPageSize } from '../../../viewer/core.ts'
import type {
    PdfViewerPageMode,
    ViewerFit,
    ViewerLayout,
    ViewerPageLayout,
    ViewerPagePlacement,
    ViewerRotation,
} from './Types/viewer.types.ts'

export const pageInset = 20
const pageGap = pageInset
/** Below this width, no tab of the sidebar opens by itself. */
export const narrowViewer = 560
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

/** The page `index` with the one beside it: what a fitted zoom is for. */
export function viewerRow(
    sizes: readonly PdfPageSize[] | undefined,
    index: number,
    mode: PdfViewerPageMode,
): readonly PdfPageSize[] {
    if (sizes === undefined) return []
    const count = mode === 'spread' ? 2 : 1
    const start = index < sizes.length ? index - (index % count) : 0
    return sizes.slice(start, start + count)
}

/**
 * The largest zoom that fits the width while the reader has chosen none:
 * 100%, or the largest zoom for `'page-width'`. For `'page'` the height of
 * the window limits it, so that the pages of `row` fit as a whole.
 */
export function viewerFitLimit(
    fit: ViewerFit | undefined,
    height: number,
    rotation: ViewerRotation,
    row: readonly PdfPageSize[],
    ratio = 1,
): number {
    if (fit === undefined) return 1
    if (fit === 'page-width' || height <= 0) return maxZoom
    const swap = rotation === 90 || rotation === 270
    const tallest = Math.max(
        1,
        ...row.map((size) => (swap ? size.width : size.height)),
    )
    // Pages round up to whole pixels: one more would need a scroll bar.
    const room = Math.max(0, Math.floor((height - 2 * pageInset) * ratio))
    const limit = room / (tallest * ratio)
    return pagePixels(tallest, limit * ratio) > room
        ? Math.max(0, room - 1) / (tallest * ratio)
        : limit
}

/** The page to show for `page`, counted from 1, in a document of `pageCount`. */
export function normalizeViewerPage(page: number, pageCount: number): number {
    return Number.isFinite(page)
        ? Math.min(pageCount, Math.max(1, Math.trunc(page)))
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

/**
 * The pixels of `points` on a page canvas drawn at `pixelScale`: what the
 * live preview and the viewer engine allocate for a page, whole pixels
 * rounded up.
 */
export function pagePixels(points: number, pixelScale: number): number {
    return Math.max(1, Math.ceil(points * pixelScale))
}

/**
 * Lays out the pages at `scale` for a screen with `ratio` device pixels per
 * CSS pixel. Each page is as large as its canvas at `scale * ratio`, so the
 * browser shows the canvas pixel for pixel instead of resampling it.
 */
export function layoutViewerPages(
    sizes: readonly PdfPageSize[],
    scale: number,
    rotation: ViewerRotation = 0,
    mode: PdfViewerPageMode = 'single',
    ratio = 1,
): ViewerLayout {
    let top = pageInset
    let maxWidth = 0
    const swap = rotation === 90 || rotation === 270
    const pixelScale = scale * ratio
    function length(points: number) {
        return pagePixels(points, pixelScale) / ratio
    }
    const pages: ViewerPageLayout[] = []
    for (let index = 0; index < sizes.length; index += 1) {
        const first = sizes[index]
        if (first === undefined) break
        const second = mode === 'spread' ? sizes[index + 1] : undefined
        const width = length(swap ? first.height : first.width)
        const height = length(swap ? first.width : first.height)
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
            const secondWidth = length(swap ? second.height : second.width)
            const secondHeight = length(swap ? second.width : second.height)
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
    ratio = 1,
    limit = 1,
): number {
    if (size === undefined || width <= 0) return 1
    const swap = rotation === 90 || rotation === 270
    const widths = [size, second].flatMap((page) =>
        page === undefined ? [] : [swap ? page.height : page.width],
    )
    const pageWidth = widths.reduce((sum, points) => sum + points, 0)
    const inset = 2 * pageInset + (second === undefined ? 0 : pageGap)
    // The pages round up to whole pixels (see `layoutViewerPages`): a row
    // that grew by a pixel would need a horizontal scroll bar.
    const room = Math.floor((width - inset) * ratio)
    function rowPixels(scale: number) {
        return widths.reduce(
            (sum, points) => sum + pagePixels(points, scale * ratio),
            0,
        )
    }
    const fit = room / (pageWidth * ratio)
    const scale =
        rowPixels(fit) > room
            ? (room - widths.length) / (pageWidth * ratio)
            : fit
    return normalizeViewerScale(Math.min(limit, scale))
}

/**
 * Turns the unrotated sheet into the page box of `width` and `height` from
 * its top left corner. The moves are whole sides of the box, so the canvas
 * keeps whole pixels; an unturned sheet needs no transform at all.
 */
export function viewerSheetTransform(
    rotation: ViewerRotation,
    width: number,
    height: number,
): string | undefined {
    switch (rotation) {
        case 0:
            return undefined
        case 90:
            return `translate(${width}px, 0px) rotate(90deg)`
        case 180:
            return `translate(${width}px, ${height}px) rotate(180deg)`
        case 270:
            return `translate(0px, ${height}px) rotate(270deg)`
    }
}

export function rotateViewerPage(rotation: ViewerRotation): ViewerRotation {
    return ((rotation + 90) % 360) as ViewerRotation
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

/**
 * The scroll position that keeps the reader's place in a new layout: the same
 * part of the same page or, without that page, the end of the last one.
 */
export function viewerAnchor(
    from: ViewerLayout,
    to: ViewerLayout,
    scrollTop: number,
    selectedPage: number | undefined,
    viewportHeight: number,
): number | undefined {
    const index = activeViewerPage(from, scrollTop + pageInset, selectedPage)
    const before = from.pages[index]
    const after = to.pages[index]
    if (before !== undefined && after !== undefined)
        return before.height === after.height
            ? scrollTop + after.top - before.top
            : after.top -
                  pageInset +
                  viewerPageProgress(before, scrollTop) * after.height
    const last = to.pages.at(-1)
    if (before === undefined || last === undefined) return undefined
    const top = last.top - pageInset
    return Math.max(top, top + last.height + 2 * pageInset - viewportHeight)
}

/** Maps each supplied PDF coordinate to CSS pixels in the rotated sheet. */
export function viewerDestination(
    page: ViewerPageLayout,
    scale: number,
    rotation: ViewerRotation,
    top: number | undefined,
    left: number | undefined,
): { readonly top: number | undefined; readonly left: number | undefined } {
    const swap = rotation === 90 || rotation === 270
    const width = swap ? page.height : page.width
    const height = swap ? page.width : page.height
    const x =
        left !== undefined && Number.isFinite(left)
            ? Math.min(width, Math.max(0, left * scale))
            : undefined
    const y =
        top !== undefined && Number.isFinite(top)
            ? Math.min(height, Math.max(0, top * scale))
            : undefined
    switch (rotation) {
        case 0:
            return { left: x, top: y }
        case 90:
            return { left: y === undefined ? undefined : height - y, top: x }
        case 180:
            return {
                left: x === undefined ? undefined : width - x,
                top: y === undefined ? undefined : height - y,
            }
        case 270:
            return { left: y, top: x === undefined ? undefined : width - x }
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
    rasterScale: number = scale,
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
    const placements: ViewerPagePlacement[] = []
    for (const page of visible) {
        const width = page.width / scale
        const height = page.height / scale
        placements.push({
            ...page,
            scale,
            renderScale: Math.min(
                rasterScale * ratio,
                Math.sqrt(pixelLimit / (width * height)),
                maxCanvasEdge / Math.max(width, height),
            ),
        })
    }
    return placements
}
