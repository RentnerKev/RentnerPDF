import PdfViewer, { type PdfViewerProps } from '@rentnerkev/pdf/viewer'
import { createRoot } from 'react-dom/client'
import { interactionDocument } from './interaction-document.tsx'

const source = { document: interactionDocument() }
const style = { height: 480 }
const classes = {
    root: 'fixture-root',
    toolbar: 'fixture-toolbar',
    button: 'fixture-button',
    downloadButton: 'fixture-download',
    searchInput: 'fixture-search',
    viewport: 'fixture-viewport',
    page: 'fixture-page',
    canvas: 'fixture-canvas',
    textLayer: 'fixture-text-layer',
    link: 'fixture-link',
    highlight: 'fixture-match',
    activeHighlight: 'fixture-current-match',
} satisfies NonNullable<PdfViewerProps['classNames']>

const container = document.getElementById('root')
if (container === null) throw new Error('The page has no #root element')
createRoot(container).render(
    <main className="fixture-viewers">
        <PdfViewer source={source} title="Default viewer" style={style} />
        <PdfViewer
            source={source}
            title="Custom viewer"
            style={style}
            className="fixture-rounded"
            classNames={classes}
        />
        <PdfViewer
            source={source}
            title="Unstyled viewer"
            style={style}
            unstyled
        />
    </main>,
)
