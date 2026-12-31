/** @jsxImportSource react */
// Snippets of the browser preview in docs/usage.md: interfaces of their own
// with `usePdf()`. The snippet test renders the components on the server.

// #region link
import { usePdf } from '@rentnerkev/pdf/react'
import { type Draft, Invoice } from './invoice.tsx'

// Renders as soon as the page shows it, because the text needs the PDF.
export function InvoiceLink({ draft }: { draft: Draft }) {
    const { state } = usePdf(<Invoice {...draft} />)
    if (state.status === 'failed') return <p>{String(state.error)}</p>
    if (state.url === undefined) return <p>Rendering …</p>
    return (
        <a href={state.url} download={`invoice-${draft.number}.pdf`}>
            Invoice ({state.pageCount} pages)
        </a>
    )
}
// #endregion link

// #region frame
/** The PDF in the viewer of the browser. */
export function InvoiceFrame({ draft }: { draft: Draft }) {
    const { state } = usePdf(<Invoice {...draft} />)
    if (state.status === 'failed') return <p>{String(state.error)}</p>
    if (state.url === undefined) return <p>Rendering …</p>
    // A key per file keeps the history of the page empty.
    return <iframe key={state.url} src={state.url} title="Invoice" />
}
// #endregion frame
