/** @jsxImportSource react */
// Snippets of the live preview in docs/usage.md: an editor next to the pages
// of its document, which a server route renders.

// #region live
import { PdfPreview } from '@rentnerkev/pdf/react'
import type { Draft } from './invoice.tsx'

// `input` is the data of the document. The pages follow every change of it.
export function ServerPreview({ draft }: { draft: Draft }) {
    return (
        <PdfPreview
            input={draft}
            render="/api/invoice-preview"
            toolbar
            className="h-full w-full"
            fallback={<p>Rendering …</p>}
        />
    )
}
// #endregion live

// #region request
import type { PreviewRenderOptions } from '@rentnerkev/pdf/react'

// What the URL does, with an own header.
export function fetchPreview(
    draft: Draft,
    { request, signal }: PreviewRenderOptions,
) {
    return fetch('/api/invoice-preview', {
        method: 'POST',
        headers: { 'content-type': 'application/json', 'x-tenant': 'example' },
        body: JSON.stringify({ input: draft, request }),
        signal,
    })
}
// #endregion request

// #region viewer
import { document, page, text } from '@rentnerkev/pdf'
import PdfViewer, { type PdfSource } from '@rentnerkev/pdf/viewer'
import { useMemo } from 'react'

function invoiceDocument(draft: Draft) {
    return document({ title: `Invoice ${draft.number}`, lang: 'en' }, [
        page({ className: 'p-page' }, [text({}, draft.customer)]),
    ])
}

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
