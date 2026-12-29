import { PdfPreview } from '@rentnerkev/pdf/react'
import { openPdf } from '@rentnerkev/pdf/viewer/core'
import { lazy, Suspense } from 'react'
import { createRoot } from 'react-dom/client'
import { query, renderDraft, useLiveFixture } from './Hooks/useLiveFixture.ts'
import { comparePixels } from './pixels.ts'

declare global {
    interface Window {
        openViewerCore: typeof openPdf
        comparePixels: typeof comparePixels
    }
}
window.openViewerCore = openPdf
window.comparePixels = comparePixels

const hasTools = query.has('tools')
const usesViewer = query.has('viewer')
const previewStyle = { width: 760, height: 700 }
const initialScale = query.get('zoom') === 'page-width' ? 'page-width' : 1

// These contain the parts of the viewer that the preview loads on demand.
const Comparison = lazy(() => import('./Components/Comparison.tsx'))
const LayoutViewer = lazy(() => import('./Components/LayoutViewer.tsx'))

/** An editor next to the preview of its document. */
function Editor() {
    const { state, handler } = useLiveFixture()
    const { draft, element } = state
    return (
        <main>
            <label>
                Customer
                <input
                    value={draft.customer}
                    onChange={handler.changeCustomer}
                />
            </label>
            <label>
                Note
                <input value={draft.note} onChange={handler.changeNote} />
            </label>
            <label>
                Items
                <input
                    type="number"
                    value={draft.items}
                    onChange={handler.changeItems}
                />
            </label>
            <output data-testid="element">{JSON.stringify(element)}</output>
            <output data-testid="error">{state.error}</output>
            {usesViewer ? (
                <Suspense fallback={null}>
                    <LayoutViewer draft={draft} />
                </Suspense>
            ) : (
                <PdfPreview
                    input={draft}
                    render={renderDraft}
                    fallback={<p>Rendering…</p>}
                    error={(error) => <p role="alert">{String(error)}</p>}
                    toolbar={hasTools}
                    sidebar={hasTools}
                    initialScale={initialScale}
                    fileName="invoice.pdf"
                    style={previewStyle}
                    onElementClick={handler.chooseElement}
                    onError={handler.showError}
                />
            )}
        </main>
    )
}

const container = document.getElementById('root')
if (container === null) throw new Error('The page has no #root element')
const name = query.get('compare')
createRoot(container).render(
    name === null ? (
        <Editor />
    ) : (
        <Suspense fallback={null}>
            <Comparison name={name} />
        </Suspense>
    ),
)
