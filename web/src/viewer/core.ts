// The canvas API can be used without installing React.
export { openPdf } from './client.ts'
export { PdfPasswordError } from './client-worker.ts'
export { preloadPdfViewer } from './preload.ts'
export type {
    OpenPdfOptions,
    PdfAnnotation,
    PdfComment,
    PdfFileOptions,
    PdfFormField,
    PdfFormValues,
    PdfHighlight,
    PdfInitialView,
    PdfInvoiceFile,
    PdfMergeSource,
    PdfOutlineItem,
    PdfViewerProgress,
    PdfPageBox,
    PdfPageComment,
    PdfPageContent,
    PdfPageLink,
    PdfPageOptions,
    PdfTextBox,
    PdfTextRun,
    PdfPageFrame,
    PdfPageSize,
    PdfDocumentSource,
    PdfSource,
    PdfViewerDocument,
    PreloadPdfViewerOptions,
    RenderPageOptions,
} from './Types/viewer.types.ts'
