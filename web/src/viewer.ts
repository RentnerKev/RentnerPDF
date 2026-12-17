'use client'

export { PdfViewer as default, PdfViewer } from './react/pdf-viewer.tsx'
export { PdfViewerProvider } from './react/pdf-viewer-provider.tsx'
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
} from './react/Types/viewer.ts'
export { openPdf, PdfPasswordError } from './viewer/core.ts'
export type {
    OpenPdfOptions,
    PdfFileOptions,
    PdfFormField,
    PdfFormValues,
    PdfMergeSource,
    PdfOutlineItem,
    PdfViewerProgress,
    PdfPageBox,
    PdfPageContent,
    PdfPageLink,
    PdfPageOptions,
    PdfTextRun,
    PdfPageFrame,
    PdfPageSize,
    PdfDocumentSource,
    PdfSource,
    PdfViewerDocument,
    RenderPageOptions,
} from './viewer/core.ts'
