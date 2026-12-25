/** Draws one page of an open PDF on the canvas. */
export type DrawPage = (
    index: number,
    scale: number,
    canvas: HTMLCanvasElement,
) => Promise<void>

/** The mean time of a page, in milliseconds, after the first pages. */
export type DrawPages = (scale: number) => Promise<number>

const warmUp = 5
const timed = 40

/** Offers the measurement to `drawing.ts`, which calls it from outside. */
export function offerDrawing(draw: DrawPage): void {
    async function drawPages(scale: number): Promise<number> {
        let start = 0
        for (let index = 0; index < warmUp + timed; index++) {
            if (index === warmUp) start = performance.now()
            const canvas = document.createElement('canvas')
            // eslint-disable-next-line no-await-in-loop -- one page after the other
            await draw(index, scale, canvas)
            // Canvases draw later than they are told to. Reading a pixel
            // waits until all of them are there.
            canvas.getContext('2d')!.getImageData(0, 0, 1, 1)
        }
        return (performance.now() - start) / timed
    }
    Object.assign(globalThis, { drawPages })
}
