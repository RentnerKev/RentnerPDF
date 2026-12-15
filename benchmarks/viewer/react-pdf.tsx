/** @jsxImportSource react */
import { createRoot } from 'react-dom/client'
import { Document, Page, pdfjs } from 'react-pdf'

pdfjs.GlobalWorkerOptions.workerSrc = '/pdf.worker.min.mjs'
createRoot(document.getElementById('viewer')!).render(
    <Document file={location.search.slice(1)}>
        <Page
            pageNumber={1}
            scale={1}
            renderTextLayer={false}
            renderAnnotationLayer={false}
        />
    </Document>,
)
