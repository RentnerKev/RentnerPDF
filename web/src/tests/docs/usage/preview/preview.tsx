/** @jsxImportSource react */
// Snippets of the browser preview in docs/usage.md: a React app that
// previews a document while it is edited. The snippet test renders the
// components on the server.

// #region preview
import { PdfPreview } from '@rentnerkev/pdf/react'
import { type Draft, Invoice } from './invoice.tsx'

// The pages follow every change of the draft.
export function InvoicePreview({
    draft,
    focusField,
}: {
    draft: Draft
    focusField: (id: string | undefined) => void
}) {
    return (
        <PdfPreview
            document={<Invoice {...draft} />}
            onElementClick={({ id }) => focusField(id)}
            toolbar
            fileName={`invoice-${draft.number}.pdf`}
            className="h-full w-full"
            fallback={<p>Rendering …</p>}
            error={(error) => <p role="alert">{String(error)}</p>}
        />
    )
}
// #endregion preview
