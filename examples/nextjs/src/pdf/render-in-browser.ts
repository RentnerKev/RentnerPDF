import { createWorkerEngine, type WorkerEngine } from '@rentnerkev/pdf'
import type { PreviewRender } from '@rentnerkev/pdf/react'
import { invoiceDocument } from './invoice-document'
import type { InvoiceDraft } from './invoice-draft'

// One engine per browser tab, started by the first render. Next.js serves
// the worker, the WebAssembly and the default fonts with the app.
let engine: Promise<WorkerEngine> | undefined
const pdfEngine = (): Promise<WorkerEngine> =>
    (engine ??= createWorkerEngine({
        worker: new Worker(new URL('./pdf.worker.ts', import.meta.url), {
            type: 'module',
        }),
    }))

/** A Web Worker lays out the pages. The draft never leaves the browser. */
export const renderInBrowser: PreviewRender<InvoiceDraft> = async (
    draft,
    options,
) => (await pdfEngine()).renderPreview(invoiceDocument(draft), options)
