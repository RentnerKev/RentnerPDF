/** @jsxImportSource react */
import {
    PdfViewerProvider,
    type PdfViewerClassNames,
} from '@rentnerkev/pdf/viewer'
import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import { Playground } from './features/playground/index.tsx'

const viewerClasses = {
    root: 'h-full rounded-none border-0',
    toolbar:
        'gap-x-2 bg-[var(--pdf-viewer-controls)] [--rentner-control-sm:2rem]',
    formField: 'focus-visible:outline-teal-600',
    button: 'rounded-md transition-colors focus-visible:outline-(--toolbar-accent)',
    input: 'rounded-md focus-visible:outline-(--toolbar-accent)',
    searchButton:
        'aria-expanded:bg-(--toolbar-selected) aria-expanded:text-(--toolbar-accent)',
    sidebarButton:
        'aria-expanded:bg-(--toolbar-selected) aria-expanded:text-(--toolbar-accent)',
    thumbnailButton:
        'aria-[current=page]:ring-1 aria-[current=page]:ring-inset aria-[current=page]:ring-teal-600',
    viewport: 'focus-visible:outline-teal-600',
    page: 'shadow-md',
    activeHighlight: 'bg-teal-400/50',
} satisfies PdfViewerClassNames

const root = document.getElementById('root')
if (root === null) throw new Error('The playground page has no #root element.')

createRoot(root).render(
    <StrictMode>
        <PdfViewerProvider classNames={viewerClasses}>
            <Playground />
        </PdfViewerProvider>
    </StrictMode>,
)
