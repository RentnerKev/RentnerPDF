import type {
    PdfPreviewElement,
    PreviewRenderOptions,
} from '@rentnerkev/pdf/react'
import { useState, type ChangeEvent } from 'react'
import { pdfEngine } from '../../pdf/engine.ts'
import { liveInvoice, type LiveDraft } from '../documents.ts'

export const query = new URLSearchParams(location.search)

/** Renders in the worker of this page. */
async function renderLocally(draft: LiveDraft, options: PreviewRenderOptions) {
    return (await pdfEngine()).renderPreview(liveInvoice(draft), options)
}

/** Renders on the server, which the Playwright process plays. */
function renderRemotely(
    draft: LiveDraft,
    { request, signal }: PreviewRenderOptions,
) {
    return fetch('/live-preview', {
        method: 'POST',
        body: JSON.stringify({ draft, request }),
        signal,
    })
}

export const renderDraft =
    query.get('route') === 'server' ? renderRemotely : renderLocally

export function useLiveFixture() {
    const [draft, setDraft] = useState<LiveDraft>({
        customer: 'Example Ltd',
        note: 'Thank you',
        items: Number(query.get('items') ?? 4),
    })
    const [element, setElement] = useState<PdfPreviewElement>()
    const [error, setError] = useState('')
    return {
        state: { draft, element, error },
        handler: {
            changeCustomer: ({ target }: ChangeEvent<HTMLInputElement>) =>
                setDraft((last) => ({ ...last, customer: target.value })),
            changeNote: ({ target }: ChangeEvent<HTMLInputElement>) =>
                setDraft((last) => ({ ...last, note: target.value })),
            changeItems: ({ target }: ChangeEvent<HTMLInputElement>) =>
                setDraft((last) => ({ ...last, items: Number(target.value) })),
            chooseElement: setElement,
            showError: (value: unknown) => setError(String(value)),
        },
    }
}
