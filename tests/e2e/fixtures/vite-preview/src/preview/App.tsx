import { Activity } from 'react'
import { InvoicePreview } from './Components/InvoicePreview.tsx'
import { InvoiceStatus } from './Components/InvoiceStatus.tsx'
import { usePreviewLogic } from './Hooks/usePreviewLogic.ts'

// A live preview: `<PdfPreview>` and `usePdf()` from the public React entry,
// in separate modules, inside an Activity the tests hide and reveal.
export function App() {
    const { state, handler } = usePreviewLogic()
    return (
        <main>
            <label>
                Customer
                <input
                    value={state.draft.customer}
                    onChange={handler.changeCustomer}
                />
            </label>
            <label>
                Items
                <input
                    type="number"
                    value={state.draft.items}
                    onChange={handler.changeItems}
                />
            </label>
            <label>
                <input
                    type="checkbox"
                    checked={state.visible}
                    onChange={handler.toggleVisible}
                />
                Show preview
            </label>
            <label>
                <input
                    type="checkbox"
                    checked={state.mounted}
                    onChange={handler.toggleMounted}
                />
                Mount preview
            </label>
            <label>
                <input
                    type="checkbox"
                    checked={state.broken}
                    onChange={handler.toggleBroken}
                />
                Broken document
            </label>
            <output data-testid="reported">{state.errors.join()}</output>
            {state.mounted && (
                <Activity mode={state.visible ? 'visible' : 'hidden'}>
                    <InvoicePreview
                        document={state.document}
                        onError={handler.reportError}
                    />
                    <InvoiceStatus document={state.document} />
                </Activity>
            )}
        </main>
    )
}
