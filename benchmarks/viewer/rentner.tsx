/** @jsxImportSource react */
import { createRoot } from 'react-dom/client'
import { PdfViewer } from '../../dist/viewer.js'

createRoot(document.getElementById('viewer')!).render(
    <PdfViewer
        source={location.search.slice(1)}
        assetBaseUrl="/"
        toolbar={false}
        initialScale={1}
    />,
)
