/** @jsxImportSource react */
import PdfViewer, {
    type PdfViewerClassNames,
    type PdfViewerToolbarOptions,
} from '@rentnerkev/pdf/viewer'
import { memo } from 'react'
import type { PreviewProps } from '../Types/playground.ts'

const previewClasses = {
    root: 'h-full rounded-none border-0',
    toolbar: 'gap-x-3 bg-[var(--pdf-viewer-controls)]',
    formField: 'focus-visible:outline-teal-600',
    button: 'rounded-md transition-colors focus-visible:outline-teal-600',
    input: 'rounded-md focus-visible:outline-teal-600',
    searchButton: 'aria-expanded:border-teal-600',
    sidebarButton: 'aria-expanded:border-teal-600',
    thumbnailButton:
        'aria-[current=page]:ring-1 aria-[current=page]:ring-inset aria-[current=page]:ring-teal-600',
    viewport: 'focus-visible:outline-teal-600',
    page: 'shadow-md',
    activeHighlight: 'bg-teal-400/50',
} satisfies PdfViewerClassNames

const toolbarWithDownload: PdfViewerToolbarOptions = { download: true }
const toolbarWithoutDownload: PdfViewerToolbarOptions = { download: false }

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
    hasFormEdits,
    onFormChange,
}: PreviewProps) {
    return (
        <section className="min-h-[60vh] min-w-0 bg-gray-100 lg:min-h-0 dark:bg-gray-900">
            {pdfUrl === undefined || pdf === undefined ? (
                <p className="p-6 text-sm text-gray-500 dark:text-gray-400">
                    {noPdfMessage[status]}
                </p>
            ) : browserPreview ? (
                <iframe
                    key={pdfUrl}
                    src={pdfUrl}
                    title="PDF preview"
                    className="h-full w-full border-0"
                />
            ) : (
                <PdfViewer
                    source={pdf}
                    title="PDF preview"
                    classNames={previewClasses}
                    sidebar
                    theme="auto"
                    fileName={downloadName}
                    onFormChange={onFormChange}
                    toolbar={
                        hasFormEdits
                            ? toolbarWithDownload
                            : toolbarWithoutDownload
                    }
                />
            )}
        </section>
    )
})
