/** @jsxImportSource react */
import { createRoot } from 'react-dom/client'
import { PdfViewer } from '../../dist/viewer.js'

createRoot(document.getElementById('viewer')!).render(
    <PdfViewer
        source="document.pdf"
        assetBaseUrl="/"
        toolbar={false}
        initialScale={1}
    />,
)
