import { createWorkerEngine, type WorkerEngine } from '@rentnerkev/pdf'
import type { PreviewRenderOptions } from '@rentnerkev/pdf/react'
import { invoiceDocument } from './invoice-document.ts'
import type { InvoiceDraft } from './invoice-draft.ts'

// One engine per browser tab, started by the first render. `rentnerPdf()` in
// vite.config.ts serves the worker, the WebAssembly engine and the default
// fonts.
let engine: Promise<WorkerEngine> | undefined

/** A Web Worker lays out the pages. The draft never leaves the browser. */
export async function renderInBrowser(
    draft: InvoiceDraft,
    options: PreviewRenderOptions,
) {
    engine ??= createWorkerEngine()
    return (await engine).renderPreview(invoiceDocument(draft), options)
}
