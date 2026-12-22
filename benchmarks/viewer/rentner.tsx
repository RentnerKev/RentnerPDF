/** @jsxImportSource react */
import { createRoot } from 'react-dom/client'
import { PdfViewer } from '../../dist/viewer.js'

createRoot(document.getElementById('viewer')!).render(
    <PdfViewer
        source="document.pdf"
        // The worker and the engine of this version lie beside its pages.
        assetBaseUrl={new URL('../', import.meta.url).href}
        toolbar={false}
        initialScale={1}
    />,
)
