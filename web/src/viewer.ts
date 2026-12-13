'use client'

export { PdfViewer as default, PdfViewer } from './react/pdf-viewer.tsx'
export type { PdfViewerProps } from './react/Types/viewer.ts'
export { openPdf } from './viewer/core.ts'
export type {
    OpenPdfOptions,
    PdfPageFrame,
    PdfPageSize,
    PdfSource,
    PdfViewerDocument,
    RenderPageOptions,
} from './viewer/core.ts'
