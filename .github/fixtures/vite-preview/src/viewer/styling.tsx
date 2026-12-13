import PdfViewer, {
    PdfViewerProvider,
    type PdfViewerClassNames,
    type PdfViewerTheme,
} from '@rentnerkev/pdf/viewer'
import { useState } from 'react'
import { createRoot } from 'react-dom/client'
import { interactionDocument } from './interaction-document.tsx'

const source = { document: interactionDocument() }
const style = { height: 480 }
const classes = {
    root: 'fixture-root fixture-rounded',
    toolbar: 'fixture-toolbar',
    button: 'fixture-button',
    searchInput: 'fixture-search',
    viewport: 'fixture-viewport',
    page: 'fixture-page',
    canvas: 'fixture-canvas',
    textLayer: 'fixture-text-layer',
    link: 'fixture-link',
    highlight: 'fixture-match',
    activeHighlight: 'fixture-current-match',
} satisfies PdfViewerClassNames

function StyledViewers() {
    const [theme, setTheme] = useState<PdfViewerTheme>('dark')
    return (
        <>
            <main className="fixture-viewers">
                <PdfViewer
                    source={source}
                    title="Default viewer"
                    style={style}
                />
                <PdfViewerProvider classNames={classes} theme={theme}>
                    <PdfViewer
                        source={source}
                        title="Custom viewer"
                        style={style}
                        classNames={{ downloadButton: 'fixture-download' }}
                    />
                </PdfViewerProvider>
                <PdfViewer
                    source={source}
                    title="Unstyled viewer"
                    style={style}
                    unstyled
                />
            </main>
            <button type="button" onClick={() => setTheme('light')}>
                Use light provider theme
            </button>
        </>
    )
}

const container = document.getElementById('root')
if (container === null) throw new Error('The page has no #root element')
createRoot(container).render(<StyledViewers />)
