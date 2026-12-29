/** @jsxImportSource react */
// Snippet of the browser preview in docs/usage.md: a button that renders a
// document in the browser and downloads it. The snippet test renders the
// component on the server.

// #region download
import { PdfDownload } from '@rentnerkev/pdf/react'
import { invoiceDocument, type Draft } from './invoice-document.ts'

export function InvoiceDownload({ draft }: { draft: Draft }) {
    return (
        <PdfDownload
            document={invoiceDocument(draft)}
            fileName={`invoice-${draft.number}.pdf`}
            fallback="Rendering …"
            error={(error) => <p role="alert">{String(error)}</p>}
        >
            Download
        </PdfDownload>
    )
}
// #endregion download
