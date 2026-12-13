/** @jsxImportSource react */
import PdfViewer, { type PdfViewerToolbarOptions } from '@rentnerkev/pdf/viewer'
import { memo } from 'react'
import type { PreviewProps } from '../Types/playground.ts'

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
                    sidebar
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
