/** @jsxImportSource react */
import PdfViewer, { type PdfViewerClassNames } from '@rentnerkev/pdf/viewer'
import type { PreviewProps } from '../Types/playground.ts'

const previewClasses = {
    root: 'h-full rounded-none border-0 bg-gray-100 text-gray-800 dark:bg-gray-950 dark:text-gray-100',
    toolbar:
        'gap-x-3 border-gray-200 bg-white dark:border-gray-800 dark:bg-gray-900',
    searchBar:
        'border-gray-200 bg-gray-50 dark:border-gray-800 dark:bg-gray-900',
    button: 'rounded-md border-gray-200 bg-white text-gray-700 transition-colors enabled:hover:bg-teal-50 enabled:hover:text-teal-800 focus-visible:outline-teal-600 dark:border-gray-700 dark:bg-gray-900 dark:text-gray-100 dark:enabled:hover:bg-teal-950 dark:enabled:hover:text-teal-200',
    input: 'rounded-md border-gray-300 bg-white focus-visible:outline-teal-600 dark:border-gray-700 dark:bg-gray-950',
    searchButton:
        'aria-expanded:border-teal-700 aria-expanded:text-teal-700 dark:aria-expanded:text-teal-300',
    viewport: 'focus-visible:outline-teal-600',
    page: 'shadow-md',
    activeHighlight: 'bg-teal-400/50',
} satisfies PdfViewerClassNames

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
                    classNames={previewClasses}
                    toolbar={{ download: false }}
                />
            )}
        </section>
    )
}
