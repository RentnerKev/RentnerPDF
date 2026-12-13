import { PdfPreview, PdfViewer } from '@rentnerkev/pdf/react'
import { createRoot } from 'react-dom/client'
import { ASSET_BASE_URL, pdfEngine } from '../pdf/engine.ts'
import { useViewerFixture } from './Hooks/useViewerFixture.ts'
import { containsColor, revisionColors } from './markers.ts'

const previewStyle = { width: '100%', height: 600, border: 'none' }

declare global {
    interface Window {
        hasRevision: (canvas: HTMLCanvasElement, revision: number) => boolean
        containsInvoiceColor: typeof containsColor
    }
}

window.containsInvoiceColor = containsColor
window.hasRevision = (canvas, revision) => {
    const context = canvas.getContext('2d')
    if (context === null || canvas.width === 0 || canvas.height === 0)
        return false
    return containsColor(
        context.getImageData(0, 0, canvas.width, Math.ceil(canvas.height / 4))
            .data,
        revisionColors[revision % revisionColors.length],
    )
}

function App() {
    const { state, handler } = useViewerFixture()
    return (
        <main data-started-at={state.startedAt} data-revision={state.revision}>
            <button type="button" onClick={handler.revise}>
                Revise invoice
            </button>
            <button type="button" onClick={handler.showSingle}>
                Single invoice
            </button>
            <button type="button" onClick={handler.showLarge}>
                Large PDF
            </button>
            <button type="button" onClick={handler.showInvalid}>
                Invalid PDF
            </button>
            <output data-testid="viewer-error">{state.errorCode}</output>
            {state.mode === 'iframe' ? (
                <PdfPreview
                    document={state.document}
                    engine={pdfEngine}
                    debounceMs={0}
                    style={previewStyle}
                    onLoad={({ currentTarget }) => {
                        currentTarget.dataset.loadedAt = String(
                            performance.now(),
                        )
                    }}
                />
            ) : state.source === undefined ? (
                <p>Generating PDF…</p>
            ) : (
                <PdfViewer
                    assetBaseUrl={ASSET_BASE_URL}
                    source={state.source}
                    onError={handler.onError}
                    style={previewStyle}
                />
            )}
        </main>
    )
}

const container = document.getElementById('root')
if (container === null) throw new Error('The page has no #root element')
createRoot(container).render(<App />)
