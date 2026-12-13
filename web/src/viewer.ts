'use client'

export { PdfViewer as default, PdfViewer } from './react/pdf-viewer.tsx'
export type {
    PdfViewerProps,
    PdfViewerClassNames,
    PdfViewerPart,
    PdfViewerToolbarOptions,
} from './react/Types/viewer.ts'
export { openPdf } from './viewer/core.ts'
export type {
    OpenPdfOptions,
    PdfPageBox,
    PdfPageContent,
    PdfPageLink,
    PdfPageOptions,
    PdfTextRun,
    PdfPageFrame,
    PdfPageSize,
    PdfSource,
    PdfViewerDocument,
    RenderPageOptions,
} from './viewer/core.ts'
