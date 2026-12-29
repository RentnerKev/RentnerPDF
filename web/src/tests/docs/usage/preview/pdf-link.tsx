/** @jsxImportSource react */
// Snippet of the browser preview in docs/usage.md: an interface of its own
// with `usePdf()`. The snippet test renders the component on the server.

// #region link
import { usePdf } from '@rentnerkev/pdf/react'
import { invoiceDocument, type Draft } from './invoice-document.ts'

// Renders as soon as the page shows it, because the text needs the PDF.
export function InvoiceLink({ draft }: { draft: Draft }) {
    const { state } = usePdf(invoiceDocument(draft))
    if (state.status === 'failed') return <p>{String(state.error)}</p>
    if (state.url === undefined) return <p>Rendering …</p>
    return (
        <a href={state.url} download={`invoice-${draft.number}.pdf`}>
            Invoice ({state.pageCount} pages)
        </a>
    )
}
// #endregion link
