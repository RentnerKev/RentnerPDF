// Browser-only functionality, safe to import during server rendering.
// The optional React component is exported from @rentnerkev/pdf/react.
export { openPdf } from './viewer/client.ts'
export type {
    OpenPdfOptions,
    PdfPageFrame,
    PdfPageSize,
    PdfSource,
    PdfViewerDocument,
    RenderPageOptions,
} from './viewer/Types/viewer.ts'
