import { createWorkerEngine, type WorkerEngine } from '@rentnerkev/pdf'
import type { PreviewRenderOptions } from '@rentnerkev/pdf/react'
import { invoiceDocument } from './invoice-document.ts'
import type { InvoiceDraft } from './invoice-draft.ts'

// One engine per browser tab, started by the first render. Vite bundles the
// worker; `rentnerPdf()` in vite.config.ts serves the WebAssembly engine and
// the default fonts.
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
