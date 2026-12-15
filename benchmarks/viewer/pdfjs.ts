import { getDocument, GlobalWorkerOptions } from 'pdfjs-dist'

GlobalWorkerOptions.workerSrc = '/pdf.worker.min.mjs'
const pdf = await getDocument({ url: location.search.slice(1) }).promise
const page = await pdf.getPage(1)
const viewport = page.getViewport({ scale: 1 })
const canvas = document.createElement('canvas')
canvas.width = Math.ceil(viewport.width)
canvas.height = Math.ceil(viewport.height)
document.getElementById('viewer')!.append(canvas)
await page.render({ canvas, viewport }).promise
