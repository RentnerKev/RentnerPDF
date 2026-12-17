/** @jsxImportSource react */
import type { ReactElement } from 'react'
import { usePdfViewerDocument } from './Hooks/usePdfViewerDocument.ts'
import { useViewerErrors } from './Hooks/useViewerErrors.ts'
import type { PdfViewerProps, ViewerTools } from './Types/viewer.ts'
import { annotationTools } from './viewer-annotation-tools.ts'
import { ViewerExport } from './viewer-export.tsx'
import { ViewerSearchBar } from './viewer-search-bar.tsx'
import { ViewerShell } from './viewer-shell.tsx'
import { ViewerSidebar } from './viewer-sidebar.tsx'
import { ViewerToolbar } from './viewer-toolbar.tsx'

const tools: ViewerTools = {
    Toolbar: ViewerToolbar,
    SearchBar: ViewerSearchBar,
    Sidebar: ViewerSidebar,
    Export: ViewerExport,
    annotations: annotationTools,
}

/**
 * Displays a PDF URL, file, byte buffer or RentnerPDF layout in a canvas viewer.
 *
 * ```tsx
 * import PdfViewer from '@rentnerkev/pdf/viewer'
 *
 * <PdfViewer source="/invoice.pdf" />
 * ```
 */
export function PdfViewer(props: PdfViewerProps): ReactElement {
    const handleError = useViewerErrors(props.onError)
    const document = usePdfViewerDocument(props, handleError)
    return (
        <ViewerShell
            {...props}
            document={document}
            tools={tools}
            onError={handleError}
        />
    )
}
