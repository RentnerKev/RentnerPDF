import { getDocument, GlobalWorkerOptions } from 'pdfjs-dist'
import { offerDrawing } from './draw-pages.ts'

GlobalWorkerOptions.workerSrc = '/pdf.worker.min.mjs'
const pdf = await getDocument({ url: 'document.pdf', disableRange: true })
    .promise
offerDrawing(async (index, scale, canvas) => {
    const page = await pdf.getPage(index + 1)
    const viewport = page.getViewport({ scale })
    canvas.width = Math.ceil(viewport.width)
    canvas.height = Math.ceil(viewport.height)
    // For the screen, PDF.js draws in steps that wait for the next frame of
    // the display. The time of a page would be that of the display.
    await page.render({ canvas, viewport, intent: 'print' }).promise
})
