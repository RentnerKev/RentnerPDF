/** @jsxImportSource react */
import PdfViewer, {
    type PdfViewerToolbarIcons,
    type PdfViewerToolbarOptions,
} from '@rentnerkev/pdf/viewer'
import {
    ArrowDown,
    ArrowUp,
    ChevronLeft,
    ChevronRight,
    Download,
    Maximize,
    Minimize,
    Minus,
    PanelLeft,
    Plus,
    Printer,
    RotateCw,
    Search,
    X,
} from 'lucide-react'
import { memo } from 'react'
import { useBrowserPdf } from '../Hooks/useBrowserPdf.ts'
import type { PreviewProps } from '../Types/playground.types.ts'
import { ActionTooltip } from './ActionTooltip.tsx'
import { ToolbarSelect } from './ToolbarSelect.tsx'

const toolbarIcons = {
    previousPageButton: <ChevronLeft />,
    nextPageButton: <ChevronRight />,
    zoomOutButton: <Minus />,
    zoomInButton: <Plus />,
    sidebarButton: <PanelLeft />,
    searchButton: <Search />,
    rotateButton: <RotateCw />,
    downloadButton: <Download />,
    printButton: <Printer />,
    fullscreenButton: <Maximize />,
    exitFullscreenButton: <Minimize />,
    previousMatchButton: <ArrowUp />,
    nextMatchButton: <ArrowDown />,
    closeSearchButton: <X />,
    movePagesUpButton: <ArrowUp />,
    movePagesDownButton: <ArrowDown />,
    rotatePagesButton: <RotateCw />,
    moveFileUpButton: <ArrowUp />,
    moveFileDownButton: <ArrowDown />,
    removeFileButton: <X />,
} satisfies PdfViewerToolbarIcons

const toolbarWithDownload: PdfViewerToolbarOptions = { download: true }
const toolbarWithoutDownload: PdfViewerToolbarOptions = {
    download: false,
    exportPages: true,
}

const noPdfMessage = {
    idle: 'Enter a document to preview its PDF.',
    loading: 'Compiling the document…',
    rendering: 'Rendering the first PDF…',
    done: 'Opening the PDF…',
    failed: 'No PDF yet. See the problems below the editor.',
} satisfies Record<PreviewProps['status'], string>

export const Preview = memo(function Preview({
    pdf,
    pdfUrl,
    status,
    browserPreview,
    downloadName,
    formValues,
    onFormChange,
}: PreviewProps) {
    const snapshot = useBrowserPdf(browserPreview ? pdf : undefined, formValues)
    const frameUrl = formValues ? snapshot?.url : pdfUrl
    return (
        <section className="relative min-h-[60vh] min-w-0 bg-gray-100 lg:min-h-0 dark:bg-gray-900">
            {pdfUrl === undefined || pdf === undefined ? (
                <p className="p-6 text-sm text-gray-500 dark:text-gray-400">
                    {noPdfMessage[status]}
                </p>
            ) : (
                (!browserPreview || formValues) && (
                    <PdfViewer
                        source={pdf}
                        title="PDF preview"
                        style={
                            browserPreview
                                ? { visibility: 'hidden' }
                                : undefined
                        }
                        sidebar
                        fileName={downloadName}
                        onFormChange={onFormChange}
                        toolbarIcons={toolbarIcons}
                        toolbarSelect={ToolbarSelect}
                        tooltip={ActionTooltip}
                        toolbar={
                            formValues
                                ? toolbarWithDownload
                                : toolbarWithoutDownload
                        }
                    />
                )
            )}
            {browserPreview &&
                pdfUrl &&
                pdf &&
                (frameUrl ? (
                    <iframe
                        key={frameUrl}
                        src={frameUrl}
                        title="PDF preview"
                        className="absolute inset-0 h-full w-full border-0"
                    />
                ) : (
                    <p role="status" className="absolute inset-0 p-6 text-sm">
                        {snapshot?.error ?? 'Preparing filled PDF…'}
                    </p>
                ))}
        </section>
    )
})
