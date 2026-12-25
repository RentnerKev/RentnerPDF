import type { PdfPageBitmap, PdfPageKind } from './Types/protocol.types.ts'
import type { PdfPageFrame } from './Types/viewer.types.ts'
import type { ViewerExports } from './Types/worker.types.ts'

interface PageCanvas {
    width: number
    height: number
    getContext(
        type: '2d',
        options: {
            readonly alpha: boolean
            readonly willReadFrequently: boolean
        },
    ): { putImageData(image: object, x: number, y: number): void } | null
    transferToImageBitmap(): PdfPageBitmap['bitmap']
}

const browser = globalThis as unknown as {
    readonly ImageData: new (
        pixels: Uint8ClampedArray<ArrayBuffer>,
        width: number,
        height: number,
    ) => object
    readonly OffscreenCanvas?: new (width: number, height: number) => PageCanvas
    readonly navigator?: { readonly userAgentData?: object }
}

// Chromium hands a page over faster as a bitmap than as pixels. Firefox has
// the same functions, but takes longer for the bitmap than it saves. Only
// Chromium has `userAgentData`, and only with HTTPS or on localhost. Without
// it, pages go out as pixels.
const hasFastBitmaps =
    browser.OffscreenCanvas !== undefined &&
    browser.navigator?.userAgentData !== undefined
let pageCanvas: PageCanvas | undefined

/**
 * The page as a bitmap. A canvas is only fast from its second page on, so the
 * first page of each size gets nothing here and goes out as pixels. So does
 * one for which the browser has no memory left.
 */
function drawBitmap(
    pixels: Uint8ClampedArray<ArrayBuffer>,
    width: number,
    height: number,
): PdfPageBitmap | undefined {
    if (!hasFastBitmaps) return undefined
    try {
        pageCanvas ??= new browser.OffscreenCanvas(0, 0)
        if (pageCanvas.width !== width || pageCanvas.height !== height) {
            pageCanvas.width = width
            pageCanvas.height = height
            return undefined
        }
        // Not on the graphics card, whose loss would leave the page empty.
        const context = pageCanvas.getContext('2d', {
            alpha: false,
            willReadFrequently: true,
        })
        if (!context) return undefined
        context.putImageData(new browser.ImageData(pixels, width, height), 0, 0)
        return { width, height, bitmap: pageCanvas.transferToImageBitmap() }
    } catch {
        return undefined
    }
}

export function takeFrame(
    viewer: ViewerExports,
    kind: PdfPageKind | undefined,
): PdfPageFrame | PdfPageBitmap {
    const width = viewer.rpdf_viewer_frame_width()
    const height = viewer.rpdf_viewer_frame_height()
    const ptr = viewer.rpdf_viewer_frame_ptr() >>> 0
    if (!ptr || !width || !height) throw new Error('Missing PDF viewer frame')
    // The WASM memory is not transferable.
    const pixels = new Uint8ClampedArray(
        viewer.memory.buffer,
        ptr,
        width * height * 4,
    )
    return (
        (kind === 'bitmap' && drawBitmap(pixels, width, height)) || {
            width,
            height,
            rgba: pixels.slice(),
        }
    )
}
