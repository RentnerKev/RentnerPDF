/** @jsxImportSource react */
// Snippets of the browser preview in docs/usage.md: a React app that
// previews a document while it is edited. The snippet test renders the
// document in a Bun Worker and the components on the server.

// #region preview
import { PdfPreview, usePdf } from '@rentnerkev/pdf/react'
import { createWorkerEngine, type WorkerEngine } from '@rentnerkev/pdf/worker'
import { invoiceDocument, type Draft } from './invoice-document.tsx'

// One worker engine per page, created on first use, so server rendering
// never creates a worker.
let engine: Promise<WorkerEngine> | undefined
export const pdfEngine = (): Promise<WorkerEngine> =>
    (engine ??= createWorkerEngine({
        worker: new Worker(new URL('./pdf.worker.ts', import.meta.url), {
            type: 'module',
        }),
    }))

// The browser's PDF viewer in an <iframe>; it renders again once the draft
// has stayed unchanged for 200 ms and keeps the previous PDF meanwhile.
export function InvoicePreview({ draft }: { draft: Draft }) {
    return (
        <PdfPreview
            document={invoiceDocument(draft)}
            engine={pdfEngine}
            title={`Invoice ${draft.number}`}
            className="h-full w-full"
            fallback={<p>Rendering …</p>}
        />
    )
}

// The hook behind it: status, page count, warnings, errors and the URL.
export function InvoiceDownload({ draft }: { draft: Draft }) {
    const { state } = usePdf(invoiceDocument(draft), { engine: pdfEngine })
    if (state.status === 'failed') return <p>{String(state.error)}</p>
    if (state.url === undefined) return <p>Rendering …</p>
    return (
        <a href={state.url} download={`invoice-${draft.number}.pdf`}>
            Download ({state.pageCount} pages)
        </a>
    )
}
// #endregion preview
