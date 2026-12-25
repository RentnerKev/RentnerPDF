/** Blocks of 8 × 8 pixels whose average color differs by more are wrong. */
const blockSize = 8
const tolerance = 24

export interface PixelDifference {
    readonly width: number
    readonly height: number
    /** Pixels with anything but white on them, as a check of the check. */
    readonly inked: number
    readonly blocks: number
    readonly wrong: number
    readonly worst: number
}

const pixels = (canvas: HTMLCanvasElement): ImageData => {
    // A copy on white: the page itself can be transparent.
    const copy = new OffscreenCanvas(canvas.width, canvas.height)
    const context = copy.getContext('2d', { willReadFrequently: true })
    if (context === null) throw new Error('No canvas')
    context.fillStyle = 'white'
    context.fillRect(0, 0, copy.width, copy.height)
    context.drawImage(canvas, 0, 0)
    return context.getImageData(0, 0, copy.width, copy.height)
}

/**
 * Two rasterizers never agree on every edge pixel. Averages of small blocks
 * cancel the antialiasing out and still show a moved glyph or a missing shape.
 */
export function comparePixels(
    actual: HTMLCanvasElement,
    expected: HTMLCanvasElement,
): PixelDifference {
    const { width, height } = expected
    const left = pixels(actual).data
    const right = pixels(expected).data
    let inked = 0
    let blocks = 0
    let wrong = 0
    let worst = 0
    for (let top = 0; top + blockSize <= height; top += blockSize) {
        for (let start = 0; start + blockSize <= width; start += blockSize) {
            const sums: [number, number, number] = [0, 0, 0]
            for (let y = top; y < top + blockSize; y++) {
                for (let x = start; x < start + blockSize; x++) {
                    const offset = (y * width + x) * 4
                    let ink = 0
                    for (const channel of [0, 1, 2] as const) {
                        const value = right[offset + channel] ?? 0
                        sums[channel] += (left[offset + channel] ?? 0) - value
                        ink += 255 - value
                    }
                    if (ink > 0) inked++
                }
            }
            const difference =
                Math.max(...sums.map(Math.abs)) / (blockSize * blockSize)
            worst = Math.max(worst, difference)
            blocks++
            if (difference > tolerance) wrong++
        }
    }
    return { width, height, inked, blocks, wrong, worst }
}
