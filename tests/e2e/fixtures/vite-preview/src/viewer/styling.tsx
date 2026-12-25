import PdfViewer, {
    PdfViewerProvider,
    type PdfViewerClassNames,
    type PdfViewerTheme,
    type PdfViewerToolbarIcons,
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
    selectMenu: 'fixture-menu',
    selectOption: 'fixture-option',
    searchInput: 'fixture-search',
    viewport: 'fixture-viewport',
    page: 'fixture-page',
    canvas: 'fixture-canvas',
    textLayer: 'fixture-text-layer',
    link: 'fixture-link',
    highlight: 'fixture-match',
    activeHighlight: 'fixture-current-match',
} satisfies PdfViewerClassNames

// SVG icons as icon sets such as lucide-react draw them.
function icon(path: string) {
    return (
        <svg
            width={16}
            height={16}
            viewBox="0 0 16 16"
            fill="none"
            stroke="currentColor"
            strokeWidth={2}
            aria-hidden="true"
            data-fixture-icon=""
        >
            <path d={path} />
        </svg>
    )
}
const icons = {
    previousPageButton: icon('M10 3 5 8l5 5'),
    nextPageButton: icon('m6 3 5 5-5 5'),
    zoomOutButton: icon('M3 8h10'),
    zoomInButton: icon('M3 8h10M8 3v10'),
    downloadButton: icon('M8 2v9M4 7l4 4 4-4M2 14h12'),
} satisfies PdfViewerToolbarIcons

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
                        toolbarIcons={icons}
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
