/** @jsxImportSource react */
// Snippets of the browser preview in docs/usage.md: a React app that
// previews a document while it is edited. The snippet test renders the
// components on the server.

// #region preview
import { PdfPreview, usePdf } from '@rentnerkev/pdf/react'
import { invoiceDocument, type Draft } from './invoice-document.ts'

// The browser's PDF viewer in an <iframe>; it renders again once the draft
// has stayed unchanged for 200 ms and keeps the previous PDF meanwhile.
export function InvoicePreview({ draft }: { draft: Draft }) {
    return (
        <PdfPreview
            document={invoiceDocument(draft)}
            title={`Invoice ${draft.number}`}
            className="h-full w-full"
            fallback={<p>Rendering …</p>}
        />
    )
}

// The hook behind it: status, page count, warnings, errors and the URL.
export function InvoiceDownload({ draft }: { draft: Draft }) {
    const { state } = usePdf(invoiceDocument(draft))
    if (state.status === 'failed') return <p>{String(state.error)}</p>
    if (state.url === undefined) return <p>Rendering …</p>
    return (
        <a href={state.url} download={`invoice-${draft.number}.pdf`}>
            Download ({state.pageCount} pages)
        </a>
    )
}
// #endregion preview
