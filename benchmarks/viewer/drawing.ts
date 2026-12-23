import type { Browser } from 'playwright'
import { documentIds, type DocumentId } from './documents.ts'
import type { DrawPages } from './draw-pages.ts'

export const drawingMethod =
    'Mean milliseconds per page for pages 6 to 45 of a PDF, drawn one after the other onto a new canvas each, from the call of the public API until a pixel of the canvas is readable. The first five pages warm the viewer up. Each trial opens the PDF in a new browser context, and no viewer keeps the pages that it has drawn. PDF.js draws with its print intent, which does not wait for frames of the display. React-PDF draws with PDF.js, and the viewer of Chromium cannot be measured from outside.'

/** Zoom levels, in CSS pixels per PDF point: a normal and a sharp display. */
const scales = [1, 2] as const

interface DrawingSample {
    readonly round: number
    readonly id: DocumentId
    readonly scale: number
    readonly viewer: string
    readonly ms: number
}

/** `scripts` has the bundle of each viewer. */
export async function measureDrawing(
    browser: Browser,
    origin: string,
    scripts: Readonly<Record<string, string>>,
    repeats: number,
): Promise<DrawingSample[]> {
    const samples: DrawingSample[] = []
    const viewers = Object.keys(scripts)
    for (let round = 0; round < repeats; round++) {
        for (const id of documentIds) {
            if (id === 's2') continue // One page
            for (const scale of scales) {
                for (let i = 0; i < viewers.length; i++) {
                    const viewer = viewers[(round + i) % viewers.length]!
                    // eslint-disable-next-line no-await-in-loop -- never benchmark two viewers at once
                    const ms = await sample(
                        browser,
                        `${origin}/${id}/`,
                        scripts[viewer]!,
                        scale,
                    )
                    console.log('drawing', round, id, scale, viewer, ms)
                    samples.push({ round, id, scale, viewer, ms })
                }
            }
        }
    }
    return samples
}

async function sample(
    browser: Browser,
    url: string,
    script: string,
    scale: number,
): Promise<number> {
    const context = await browser.newContext()
    try {
        const page = await context.newPage()
        await page.goto(url)
        const ms = await page.evaluate(
            async ([source, zoom]) => {
                await import(source)
                const { drawPages } = globalThis as unknown as {
                    drawPages: DrawPages
                }
                return drawPages(zoom)
            },
            [script, scale] as const,
        )
        return Math.round(ms * 100) / 100
    } finally {
        await context.close()
    }
}
