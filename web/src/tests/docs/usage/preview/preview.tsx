/** @jsxImportSource react */
// Snippets of the browser preview in docs/usage.md: a React app that
// previews a document while it is edited. The snippet test renders the
// component on the server.

// #region preview
import { PdfPreview } from '@rentnerkev/pdf/react'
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
            error={(error) => <p role="alert">{String(error)}</p>}
        />
    )
}
// #endregion preview
