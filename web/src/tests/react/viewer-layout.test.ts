import { expect, test } from 'bun:test'
import {
    layoutViewerPages,
    pageInset,
    viewerPageAt,
    viewerScrollHeight,
    visibleViewerPages,
} from '../../react/viewer-layout.ts'

test('virtualizes a far-away viewport using the actual mixed page heights', () => {
    const sizes = Array.from({ length: 10_000 }, (_, index) => ({
        width: 600,
        height: index % 2 === 0 ? 800 : 400,
    }))
    const layout = layoutViewerPages(sizes, 1)
    const page = layout.pages[7_499]
    if (page === undefined) throw new Error('Missing fixture page')

    expect(viewerPageAt(layout.pages, page.top)).toBe(page.index)
    expect(viewerPageAt(layout.pages, page.top + page.height)).toBe(7_500)
    expect(
        visibleViewerPages(layout, page.top - pageInset, 600, 1, 1).map(
            ({ index }) => index,
        ),
    ).toEqual([7_499, 7_500])
})

test('allows scrolling and jumping to the final page even when it fits', () => {
    const layout = layoutViewerPages(
        [
            { width: 600, height: 850 },
            { width: 600, height: 300 },
        ],
        0.25,
    )
    const height = 600
    const bottom = viewerScrollHeight(layout, height) - height

    expect(viewerPageAt(layout.pages, bottom + pageInset)).toBe(1)
    expect(
        visibleViewerPages(layout, bottom, height, 0.25, 1).map(
            ({ index }) => index,
        ),
    ).toEqual([1])
})

test('keeps the raster budget within bounds with many short visible pages', () => {
    const sizes = Array.from({ length: 100 }, () => ({
        width: 3_000,
        height: 50,
    }))
    const layout = layoutViewerPages(sizes, 4)
    const viewportHeight = 5_000
    const pages = visibleViewerPages(layout, 0, viewportHeight, 4, 2)

    expect(pages).toHaveLength(23)
    for (const { width, height, renderScale } of pages) {
        expect((Math.max(width, height) / 4) * renderScale).toBeLessThanOrEqual(
            4096,
        )
    }
    const pixels = pages.reduce(
        (sum, { width, height, renderScale }) =>
            sum +
            Math.ceil((width / 4) * renderScale) *
                Math.ceil((height / 4) * renderScale),
        0,
    )
    expect(pixels).toBeLessThan(12_000_000)
})
