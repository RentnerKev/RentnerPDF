/** @jsxImportSource react */
import type { ReactElement } from 'react'
import { usePdfViewerDocument } from './Hooks/usePdfViewerDocument.ts'
import { useViewerErrors } from '../../Hooks/useViewerErrors.ts'
import { onDemand } from '../../on-demand.ts'
import type { PdfViewerProps, ViewerTools } from './Types/viewer.types.ts'
import { annotationTools } from './viewer-annotation-tools.ts'
import { ViewerExport } from './Components/ViewerExport.tsx'
import { ViewerSearchBar } from './Components/ViewerSearchBar.tsx'
import { ViewerShell } from './Components/ViewerShell.tsx'
import { ViewerSidebar } from './Components/ViewerSidebar.tsx'
import { ViewerToolbar } from './Components/ViewerToolbar.tsx'

const tools: ViewerTools = {
    Toolbar: ViewerToolbar,
    SearchBar: ViewerSearchBar,
    Sidebar: ViewerSidebar,
    Export: ViewerExport,
    annotations: annotationTools,
    // Few apps show invoices, so the others do not load it.
    Invoice: onDemand(
        async () =>
            (await import('./Components/ViewerInvoice.tsx')).ViewerInvoice,
    ),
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
