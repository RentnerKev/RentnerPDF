import { afterAll, beforeAll, expect, test } from 'bun:test'
import { paintCanvasFrame } from '../../../../../react/Components/PdfViewer/Hooks/usePdfViewerPage.ts'
import type { BrowserCanvas } from '../../../../../react/Components/PdfViewer/Types/viewer.types.ts'
import { renderPageView } from '../../../../../viewer/internal-document.ts'
import type {
    InternalRenderOptions,
    InternalViewerDocument,
} from '../../../../../viewer/Types/document.types.ts'
import type {
    PdfPageBitmap,
    PdfPageKind,
} from '../../../../../viewer/Types/protocol.types.ts'
import type { PdfPageFrame } from '../../../../../viewer/Types/viewer.types.ts'
import { fakeDocument } from '../viewer-screen.tsx'

class PageImage {
    constructor(
        readonly data: Uint8ClampedArray,
        readonly width: number,
        readonly height: number,
    ) {}
}

const scope = globalThis as unknown as { ImageData: unknown }
const original = scope.ImageData
beforeAll(() => {
    scope.ImageData = PageImage
})
afterAll(() => {
    scope.ImageData = original
})

const bitmap = { close() {} }
const rgba = new Uint8ClampedArray(8)

/** A document whose worker has bitmaps, and the kinds of pages it drew. */
function documentWithBitmaps() {
    const kinds: (PdfPageKind | undefined)[] = []
    async function draw(
        _index: number,
        { kind }: InternalRenderOptions = {},
    ): Promise<PdfPageFrame | PdfPageBitmap> {
        kinds.push(kind)
        return kind === 'bitmap'
            ? { width: 2, height: 1, bitmap }
            : { width: 2, height: 1, rgba }
    }
    const document: InternalViewerDocument = {
        ...fakeDocument(),
        [renderPageView]: draw as InternalViewerDocument[typeof renderPageView],
    }
    return { document, kinds }
}

/** A canvas that lists what it shows, each with its size at that time. */
function pageCanvas() {
    const shown: unknown[] = []
    function show(way: string) {
        return (image: object, x: number, y: number) => {
            shown.push([way, image, x, y, canvas.width, canvas.height])
        }
    }
    const canvas: BrowserCanvas = {
        width: 0,
        height: 0,
        getContext: () => ({
            putImageData: show('pixels'),
            drawImage: show('bitmap'),
        }),
    }
    return { canvas, shown }
}

test('shows visible pages from bitmaps and thumbnails from pixels', async () => {
    const { document, kinds } = documentWithBitmaps()
    const { canvas, shown } = pageCanvas()
    for (const priority of ['visible', 'background'] as const)
        // eslint-disable-next-line no-await-in-loop -- one canvas
        expect(await paintCanvasFrame(document, canvas, 0, { priority })).toBe(
            true,
        )
    expect(kinds).toEqual(['bitmap', undefined])
    expect(shown).toEqual([
        ['bitmap', bitmap, 0, 0, 2, 1],
        ['pixels', new PageImage(rgba, 2, 1), 0, 0, 2, 1],
    ])
})

test('leaves the canvas alone when the page is no longer wanted', async () => {
    const { document } = documentWithBitmaps()
    const { canvas, shown } = pageCanvas()
    const controller = new AbortController()
    const painting = paintCanvasFrame(document, canvas, 0, {
        priority: 'visible',
        signal: controller.signal,
    })
    controller.abort()
    expect(await painting).toBe(false)
    expect(shown).toEqual([])
})
