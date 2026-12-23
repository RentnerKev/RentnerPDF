import { openPdf } from '../../dist/viewer/core.js'
import { offerDrawing } from './draw-pages.ts'

const pdf = await openPdf('document.pdf', {
    // The worker and the engine of this version lie beside its pages.
    assetBaseUrl: new URL('../', import.meta.url).href,
    rangeRequests: false,
    // PDF.js does not keep the pages that it has drawn.
    cacheBytes: 0,
})
offerDrawing(async (index, scale, canvas) => {
    const { rgba, width, height } = await pdf.renderPage(index, { scale })
    canvas.width = width
    canvas.height = height
    // PDF.js asks for the same kind of canvas.
    const context = canvas.getContext('2d', {
        alpha: false,
        willReadFrequently: true,
    })!
    context.putImageData(new ImageData(rgba, width, height), 0, 0)
})
