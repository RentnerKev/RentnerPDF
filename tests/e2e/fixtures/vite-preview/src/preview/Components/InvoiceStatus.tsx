import type { RenderInput } from '@rentnerkev/pdf'
import { usePdf } from '@rentnerkev/pdf/react'
import { errorText } from '../error-text.ts'
import { loggedEngine } from '../renderer-log.ts'

const statusEngine = loggedEngine('status')

/** `usePdf` itself: status, page count, error and a download link. */
export function InvoiceStatus({ document }: { document: RenderInput }) {
    const { state } = usePdf(document, { engine: statusEngine })
    return (
        <section aria-label="Status">
            <output data-testid="status">{state.status}</output>
            <output data-testid="pages">{state.pageCount ?? ''}</output>
            <output data-testid="error">{errorText(state.error)}</output>
            {state.url !== undefined && (
                <a
                    data-testid="download"
                    href={state.url}
                    download="invoice.pdf"
                >
                    Download
                </a>
            )}
        </section>
    )
}
