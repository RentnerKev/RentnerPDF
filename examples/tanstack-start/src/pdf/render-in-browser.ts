import { createWorkerEngine, type WorkerEngine } from '@rentnerkev/pdf'
import type { PreviewRender } from '@rentnerkev/pdf/react'
import { invoiceDocument } from './invoice-document.ts'
import type { InvoiceDraft } from './invoice-draft.ts'

// One engine per browser tab, started by the first render. Vite bundles the
// worker; `rentnerPdfAssets()` in vite.config.ts serves the WebAssembly
// engine and the default fonts under /rentnerpdf/.
let engine: Promise<WorkerEngine> | undefined
const pdfEngine = (): Promise<WorkerEngine> =>
    (engine ??= createWorkerEngine({
        worker: new Worker(new URL('./pdf.worker.ts', import.meta.url), {
            type: 'module',
        }),
        assetBaseUrl: '/rentnerpdf/',
    }))

/** A Web Worker lays out the pages. The draft never leaves the browser. */
export const renderInBrowser: PreviewRender<InvoiceDraft> = async (
    draft,
    options,
) => (await pdfEngine()).renderPreview(invoiceDocument(draft), options)
