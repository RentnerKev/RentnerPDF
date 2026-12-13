import { expect, test } from 'bun:test'
import {
    fitViewerScale,
    layoutViewerPages,
    pageInset,
    rotateViewerPage,
    viewerDestination,
    viewerPageAt,
    viewerScrollHeight,
    visibleViewerPages,
} from '../../react/viewer-layout.ts'

test('lays out rotated sheets and maps destination points in their display space', () => {
    const sizes = [
        { width: 400, height: 700 },
        { width: 150, height: 200 },
    ]
    const angles = [0, 90, 180, 270] as const
    const positions = {
        0: { left: 200, top: 160 },
        90: { left: 1_240, top: 200 },
        180: { left: 600, top: 1_240 },
        270: { left: 160, top: 600 },
    }
    const clockwise = { 0: 90, 90: 180, 180: 270, 270: 0 } as const
    for (const angle of angles) {
        const layout = layoutViewerPages(sizes, 2, angle)
        const [first, second] = layout.pages
        if (first === undefined || second === undefined)
            throw new Error('Missing fixture page')

        const swapped = angle === 90 || angle === 270
        expect([first.width, first.height]).toEqual(
            swapped ? [1400, 800] : [800, 1400],
        )
        expect(second.top).toBe(first.top + first.height + pageInset)
        expect(viewerDestination(first, 2, angle, 80, 100)).toEqual(
            positions[angle],
        )
        expect(rotateViewerPage(angle)).toBe(clockwise[angle])
    }

    expect(fitViewerScale(sizes[0], 600, 0)).toBe(1)
    expect(fitViewerScale(sizes[0], 600, 90)).toBe(0.8)
})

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
