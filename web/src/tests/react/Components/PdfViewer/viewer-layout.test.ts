import { expect, test } from 'bun:test'
import {
    activeViewerPage,
    fitViewerScale,
    layoutViewerPages,
    pageInset,
    pagePixels,
    rotateViewerPage,
    thumbnailRowHeight,
    viewerAnchor,
    viewerDestination,
    viewerFitLimit,
    viewerRow,
    viewerPageAt,
    viewerScrollHeight,
    viewerSheetTransform,
    visibleThumbnailRange,
    visibleViewerPages,
} from '../../../../react/Components/PdfViewer/viewer-layout.ts'

const a4 = { width: 595.28, height: 841.89 }

test('makes each page as large as its canvas in device pixels', () => {
    for (const ratio of [1, 1.25, 1.5, 2])
        for (const scale of [0.5, 0.77, 1, 1.5]) {
            const layout = layoutViewerPages(
                [a4, a4],
                scale,
                0,
                'single',
                ratio,
            )
            const pages = visibleViewerPages(layout, 0, 2_000, scale, ratio)
            for (const page of pages) {
                // The canvas the renderers allocate for this page.
                const canvas = [a4.width, a4.height].map((points) =>
                    pagePixels(points, page.renderScale),
                )
                expect([page.width, page.height].map((v) => v * ratio)).toEqual(
                    canvas,
                )
            }
        }
    const [page] = layoutViewerPages([a4], 1).pages
    expect([page?.width, page?.height]).toEqual([596, 842])
})

const pageWidth = viewerFitLimit('page-width', 0, 0, [a4])

test('fits the width without a page that rounds into a scroll bar', () => {
    const narrow = { width: 400.5, height: 600.25 }
    // From 400 pixels on, the spread fits above the smallest zoom.
    for (const ratio of [1, 1.25, 1.5, 2])
        for (let width = 400; width < 1_400; width += 7) {
            for (const [mode, second, limit] of [
                ['single', undefined, 1],
                ['spread', narrow, 1],
                ['single', undefined, pageWidth],
                ['spread', narrow, pageWidth],
            ] as const) {
                const scale = fitViewerScale(a4, width, 0, second, ratio, limit)
                const layout = layoutViewerPages(
                    [a4, narrow],
                    scale,
                    0,
                    mode,
                    ratio,
                )
                expect(layout.width).toBeLessThanOrEqual(width)
            }
        }
})

test('fits the page width beyond 100% only for page-width', () => {
    expect(viewerFitLimit(undefined, 500, 0, [a4])).toBe(1)
    const limit = pageWidth
    expect(fitViewerScale(a4, 1_400, 0)).toBe(1)
    const scale = fitViewerScale(a4, 1_400, 0, undefined, 1, limit)
    expect(scale).toBeGreaterThan(2.28)
    expect(layoutViewerPages([a4], scale).width).toBeLessThanOrEqual(1_400)
    // A narrow window still fits below 100%, a very wide one stops at 400%.
    expect(fitViewerScale(a4, 340, 0, undefined, 1, limit)).toBe(
        fitViewerScale(a4, 340, 0),
    )
    expect(fitViewerScale(a4, 10_000, 0, undefined, 1, limit)).toBe(4)
})

test('fits a page as a whole without a pixel more than the window', () => {
    for (const ratio of [1, 1.25, 1.5, 2])
        for (let height = 300; height < 900; height += 7) {
            const limit = viewerFitLimit('page', height, 0, [a4], ratio)
            const scale = fitViewerScale(a4, 9_000, 0, undefined, ratio, limit)
            const layout = layoutViewerPages([a4], scale, 0, 'single', ratio)
            expect(layout.height).toBeLessThanOrEqual(height)
            expect(layout.height).toBeGreaterThan(height - 3)
        }
})

test('fits the page that a document opens at with the one beside it', () => {
    const wide = { width: 1191, height: 842 }
    const sizes = [a4, wide, a4]
    expect(viewerRow(sizes, 1, 'single')).toEqual([wide])
    expect(viewerRow(sizes, 1, 'spread')).toEqual([a4, wide])
    expect(viewerRow(sizes, 2, 'spread')).toEqual([a4])
    expect(viewerRow(sizes, 9, 'single')).toEqual([a4])
    expect(viewerRow(undefined, 0, 'single')).toEqual([])
})

test('turns a sheet from its corner by whole sides of the page box', () => {
    expect(viewerSheetTransform(0, 596, 842)).toBeUndefined()
    expect(viewerSheetTransform(90, 842, 596)).toBe(
        'translate(842px, 0px) rotate(90deg)',
    )
    expect(viewerSheetTransform(180, 596, 842)).toBe(
        'translate(596px, 842px) rotate(180deg)',
    )
    expect(viewerSheetTransform(270, 842, 596)).toBe(
        'translate(0px, 596px) rotate(270deg)',
    )
})

test('lays out mixed-size spreads and centers an unpaired final page', () => {
    const sizes = [
        { width: 400, height: 300 },
        { width: 550, height: 720 },
        { width: 490, height: 630 },
    ]
    const layout = layoutViewerPages(sizes, 1, 0, 'spread')
    const [left, right, last] = layout.pages
    if (left === undefined || right === undefined || last === undefined)
        throw new Error('Missing fixture page')

    expect(left.top).toBe(right.top)
    expect(
        right.centerOffset -
            right.width / 2 -
            (left.centerOffset + left.width / 2),
    ).toBe(pageInset)
    expect(last.top).toBe(right.top + right.height + pageInset)
    expect(last.centerOffset).toBe(0)
    expect(layout.width).toBe(1_010)
    expect(fitViewerScale(sizes[0], 1010, 0, sizes[1])).toBe(1)
    expect(activeViewerPage(layout, left.top, 1)).toBe(1)
    expect(activeViewerPage(layout, left.top + left.height, 0)).toBe(1)
    expect(activeViewerPage(layout, last.top, 1)).toBe(2)
    expect(
        visibleViewerPages(layout, left.top + left.height, 150, 1, 1).map(
            ({ index }) => index,
        ),
    ).toEqual([1])
})

test('virtualizes the thumbnail list around its own viewport', () => {
    expect(visibleThumbnailRange(10_000, 0, 0)).toEqual([0, 0])
    expect(visibleThumbnailRange(10_000, -10, 2 * thumbnailRowHeight)).toEqual([
        0, 3,
    ])
    expect(
        visibleThumbnailRange(
            10_000,
            900 * thumbnailRowHeight,
            3 * thumbnailRowHeight,
        ),
    ).toEqual([899, 904])
    expect(
        visibleThumbnailRange(
            10_000,
            9_998 * thumbnailRowHeight,
            2 * thumbnailRowHeight,
        ),
    ).toEqual([9_997, 10_000])
})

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

test('rotates a destination with only one coordinate without inventing the other', () => {
    const sizes = [{ width: 400, height: 700 }]
    const cases = [
        { angle: 0, topOnly: [undefined, 160], leftOnly: [200, undefined] },
        { angle: 90, topOnly: [1_240, undefined], leftOnly: [undefined, 200] },
        { angle: 180, topOnly: [undefined, 1_240], leftOnly: [600, undefined] },
        { angle: 270, topOnly: [160, undefined], leftOnly: [undefined, 600] },
    ] as const
    for (const { angle, topOnly, leftOnly } of cases) {
        const [page] = layoutViewerPages(sizes, 2, angle).pages
        if (page === undefined) throw new Error('Missing fixture page')

        expect(viewerDestination(page, 2, angle, 80, undefined)).toEqual({
            left: topOnly[0],
            top: topOnly[1],
        })
        expect(viewerDestination(page, 2, angle, undefined, 100)).toEqual({
            left: leftOnly[0],
            top: leftOnly[1],
        })
    }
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

test('keeps the reading position when a new layout replaces the pages', () => {
    const size = { width: 600, height: 800 }
    function lay(count: number, first = size) {
        return layoutViewerPages(
            Array.from({ length: count }, (_, index) => (index ? size : first)),
            1,
            0,
        )
    }
    const before = lay(5)
    const top = before.pages[2]!.top + 300
    // An edit elsewhere leaves the page where it is.
    expect(viewerAnchor(before, lay(9), top, undefined, 700)).toBe(top)
    // A page above grew: the same content moves along.
    const taller = lay(5, { width: 600, height: 1000 })
    expect(viewerAnchor(before, taller, top, undefined, 700)).toBe(top + 200)
    // The page is gone: the end of the nearest one that is left.
    const shorter = lay(2)
    const last = shorter.pages[1]!
    const end = viewerAnchor(before, shorter, top, undefined, 700)!
    expect(end).toBe(last.top + last.height + pageInset - 700)
    expect(activeViewerPage(shorter, end + pageInset, undefined)).toBe(1)
    expect(viewerAnchor(lay(1), { ...before, pages: [] }, 0, 0, 700)).toBe(
        undefined,
    )
})
