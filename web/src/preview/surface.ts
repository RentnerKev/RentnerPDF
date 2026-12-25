import type { Bitmap, Canvas, Context, Path } from './Types/canvas.types.ts'

/** The browser APIs the preview uses besides the canvas context. */
export const browser = globalThis as unknown as {
    readonly Path2D: new () => Path
    readonly OffscreenCanvas?: new (width: number, height: number) => Canvas
    readonly ImageData: new (
        pixels: Uint8ClampedArray<ArrayBuffer>,
        width: number,
        height: number,
    ) => object
    readonly document: { createElement(name: 'canvas'): Canvas }
    createImageBitmap(
        source: object,
        options?: {
            readonly imageOrientation?: 'none'
            readonly premultiplyAlpha?: 'premultiply'
        },
    ): Promise<Bitmap>
}

/**
 * A canvas that is not on the page. Safari before 16.4 has no
 * `OffscreenCanvas`.
 */
export function createSurface(
    width: number,
    height: number,
    settings?: { readonly alpha?: boolean },
): Context {
    let canvas: Canvas
    if (browser.OffscreenCanvas === undefined) {
        canvas = browser.document.createElement('canvas')
        canvas.width = width
        canvas.height = height
    } else canvas = new browser.OffscreenCanvas(width, height)
    const context = canvas.getContext('2d', settings)
    if (context === null) throw new Error('could not create a 2D canvas')
    return context
}
