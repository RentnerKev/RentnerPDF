import type { PreviewRenderOptions } from '@rentnerkev/pdf/react'
import type { InvoiceDraft } from './invoice-draft.ts'

/** The preview route lays out the pages. The browser loads no WebAssembly. */
export function renderOnServer(
    draft: InvoiceDraft,
    { request, signal }: PreviewRenderOptions,
) {
    return fetch('/api/invoice-preview', {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ draft, request }),
        signal,
    })
}
