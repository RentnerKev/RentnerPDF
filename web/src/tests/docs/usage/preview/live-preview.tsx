/** @jsxImportSource react */
// Snippets of the live preview in docs/usage.md: an editor next to the pages
// of its document, rendered by a server route or by the page's own worker.

// #region live
import { PdfPreview, type PreviewRenderOptions } from '@rentnerkev/pdf/react'
import type { Draft } from './invoice-document.ts'

function fetchPreview(draft: Draft, { request, signal }: PreviewRenderOptions) {
    return fetch('/api/invoice-preview', {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ draft, request }),
        signal,
    })
}

// `input` is the data of the document. The pages follow every change of it.
export function InvoiceEditorPreview({
    draft,
    focusField,
}: {
    draft: Draft
    focusField: (id: string | undefined) => void
}) {
    return (
        <PdfPreview
            input={draft}
            render={fetchPreview}
            onElementClick={({ id }) => focusField(id)}
            toolbar
            className="h-full w-full"
            fallback={<p>Rendering …</p>}
        />
    )
}
// #endregion live

// #region worker
import { invoiceDocument } from './invoice-document.ts'
import { pdfEngine } from './preview.tsx'

export async function renderInWorker(
    draft: Draft,
    options: PreviewRenderOptions,
) {
    return (await pdfEngine()).renderPreview(invoiceDocument(draft), options)
}
// #endregion worker

// #region viewer
import PdfViewer, { type PdfSource } from '@rentnerkev/pdf/viewer'
import { useMemo } from 'react'

export function InvoiceViewer({
    draft,
    fonts,
}: {
    draft: Draft
    fonts: readonly Uint8Array[]
}) {
    const source = useMemo<PdfSource>(
        () => ({ document: invoiceDocument(draft), fonts, defaultFont: false }),
        [draft, fonts],
    )
    return <PdfViewer source={source} className="h-full w-full" />
}
// #endregion viewer
