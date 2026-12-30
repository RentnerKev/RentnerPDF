'use client'

export {
    PdfViewer as default,
    PdfViewer,
} from './react/Components/PdfViewer/PdfViewer.tsx'
export { PdfViewerProvider } from './react/Components/PdfViewer/PdfViewerProvider.tsx'
export { viewerGerman } from './react/Components/PdfViewer/viewer-german.ts'
export type {
    PdfViewerProps,
    PdfViewerProviderProps,
    PdfViewerTheme,
    PdfViewerSidebarTab,
    PdfViewerPageMode,
    PdfViewerClassNames,
    PdfViewerPart,
    PdfViewerToolbarIcons,
    PdfViewerToolbarOptions,
    PdfViewerToolbarSelectProps,
    PdfViewerTooltipProps,
} from './react/Components/PdfViewer/Types/viewer.types.ts'
export type {
    PdfViewerCodeNames,
    PdfViewerLanguage,
    PdfViewerTexts,
    PdfViewerUnitName,
} from './react/Components/PdfViewer/Types/viewer-language.types.ts'
export { openPdf, PdfPasswordError, preloadPdfViewer } from './viewer/core.ts'
export type {
    OpenPdfErrorOptions,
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
    PdfOpenError,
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
} from './viewer/core.ts'
