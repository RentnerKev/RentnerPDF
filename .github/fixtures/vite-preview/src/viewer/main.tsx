import { PdfPreview } from '@rentnerkev/pdf/react'
import PdfViewer, {
    openPdf,
    preloadPdfViewer,
    viewerGerman,
} from '@rentnerkev/pdf/viewer'
import viewerEngineUrl from '@rentnerkev/pdf/viewer/wasm-binary?url'
import { createRoot } from 'react-dom/client'
import { pdfEngine } from '../pdf/engine.ts'
import { ControlledViewer } from './Components/ControlledViewer.tsx'
import { query, useViewerFixture } from './Hooks/useViewerFixture.ts'
import { interactionDocument } from './interaction-document.tsx'
import { viewerInvoice } from './invoice.ts'
import { containsColor, revisionColors } from './markers.ts'

const previewStyle = { width: '100%', height: 600, border: 'none' }
const toolbarChoice = query.get('toolbar')
const toolbar =
    toolbarChoice === 'none'
        ? false
        : toolbarChoice === 'limited'
          ? { search: false, print: false, download: false }
          : toolbarChoice === 'invoice'
            ? { invoice: true }
            : undefined
const language = query.get('language') === 'de' ? viewerGerman : undefined

declare global {
    interface Window {
        openViewerCore: typeof openPdf
        preloadPdfViewer: typeof preloadPdfViewer
        viewerEngineUrl: string
        viewerProgress?: { loaded: number; total?: number }
        viewerChanges?: Readonly<Record<string, string>>
        hasRevision: (canvas: HTMLCanvasElement, revision: number) => boolean
        containsInvoiceColor: typeof containsColor
        createViewerBytes: (
            revision: number,
        ) => Promise<Uint8Array<ArrayBuffer>>
        createInteractionBytes: () => Promise<Uint8Array<ArrayBuffer>>
    }
}

window.openViewerCore = openPdf
window.preloadPdfViewer = preloadPdfViewer
window.viewerEngineUrl = viewerEngineUrl
window.containsInvoiceColor = containsColor
window.createViewerBytes = async (revision) =>
    (await pdfEngine()).render(viewerInvoice(false, revision))
window.createInteractionBytes = async () =>
    (await pdfEngine()).render(interactionDocument())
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
            {state.mode === 'sources' && (
                <input
                    type="file"
                    aria-label="PDF file"
                    accept="application/pdf"
                    onChange={({ currentTarget }) => {
                        const file = currentTarget.files?.[0]
                        if (file !== undefined) handler.openSource(file)
                    }}
                />
            )}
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
                <p>
                    {state.mode === 'sources'
                        ? 'Choose a PDF.'
                        : 'Generating PDF…'}
                </p>
            ) : query.has('control') ? (
                <ControlledViewer source={state.source} style={previewStyle} />
            ) : (
                <PdfViewer
                    source={state.source}
                    toolbar={toolbar}
                    language={language}
                    onProgress={(progress) => {
                        window.viewerProgress = progress
                    }}
                    onFormChange={(values) => {
                        window.viewerChanges = values
                    }}
                    classNames={
                        query.has('features')
                            ? {
                                  formText: 'custom-text',
                                  sidebar: 'custom-sidebar',
                                  passwordInput: 'custom-password',
                              }
                            : undefined
                    }
                    fileName={query.get('fileName') ?? undefined}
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
