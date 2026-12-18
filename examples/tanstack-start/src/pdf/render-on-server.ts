import type { PreviewRender } from '@rentnerkev/pdf/react'
import type { InvoiceDraft } from './invoice-draft.ts'

/** The preview route lays out the pages. The browser loads no WebAssembly. */
export const renderOnServer: PreviewRender<InvoiceDraft> = (
    draft,
    { request, signal },
) =>
    fetch('/api/invoice-preview', {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ draft, request }),
        signal,
    })
