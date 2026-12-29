import { PdfPreview, usePdf } from '@rentnerkev/pdf/react'
import { useDraftLogic } from './Hooks/useDraftLogic.ts'

// Rendering without any setup: no worker file and no engine. The hook and
// the preview share the engine that the package starts.
export function App() {
    const { state, handler } = useDraftLogic()
    const pdf = usePdf(state.document).state
    return (
        <main>
            <label>
                Customer
                <input
                    value={state.customer}
                    onChange={handler.changeCustomer}
                />
            </label>
            <button type="button" onClick={handler.show}>
                Show
            </button>
            <output data-testid="status">{pdf.status}</output>
            <output data-testid="pages">{pdf.pageCount ?? ''}</output>
            <output data-testid="error">
                {pdf.error === undefined ? '' : String(pdf.error)}
            </output>
            <PdfPreview
                document={state.document}
                title="Invoice preview"
                fallback={<p data-testid="fallback">Rendering …</p>}
            />
        </main>
    )
}
