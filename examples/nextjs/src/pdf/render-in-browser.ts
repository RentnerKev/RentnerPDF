import { createWorkerEngine, type WorkerEngine } from '@rentnerkev/pdf'
import type { PreviewRenderOptions } from '@rentnerkev/pdf/react'
import { invoiceDocument } from './invoice-document'
import type { InvoiceDraft } from './invoice-draft'

// One engine per browser tab, started by the first render. Next.js serves
// the worker, the WebAssembly and the default fonts with the app.
let engine: Promise<WorkerEngine> | undefined
function pdfEngine(): Promise<WorkerEngine> {
    return (engine ??= createWorkerEngine({
        worker: new Worker(new URL('./pdf.worker.ts', import.meta.url), {
            type: 'module',
        }),
    }))
}

/** A Web Worker lays out the pages. The draft never leaves the browser. */
export async function renderInBrowser(
    draft: InvoiceDraft,
    options: PreviewRenderOptions,
) {
    return (await pdfEngine()).renderPreview(invoiceDocument(draft), options)
}
