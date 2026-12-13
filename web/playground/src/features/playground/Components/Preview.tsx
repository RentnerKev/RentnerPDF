/** @jsxImportSource react */
import { PdfViewer } from '@rentnerkev/pdf/react'
import type { PreviewProps } from '../Types/playground.ts'

const noPdfMessage = {
    idle: 'Enter a document to preview its PDF.',
    loading: 'Compiling the document…',
    rendering: 'Rendering the first PDF…',
    done: 'Opening the PDF…',
    failed: 'No PDF yet. See the problems below the editor.',
} satisfies Record<PreviewProps['status'], string>

export function Preview({ pdf, pdfUrl, status, browserPreview }: PreviewProps) {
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
                    assetBaseUrl="./"
                    style={{ height: '100%', border: 0, borderRadius: 0 }}
                />
            )}
        </section>
    )
}
