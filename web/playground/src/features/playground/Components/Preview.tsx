/** @jsxImportSource react */
import type { PreviewProps } from '../Types/playground.ts'

const noPdfMessage = {
    idle: 'Enter a document to preview its PDF.',
    loading: 'Compiling the document…',
    rendering: 'Rendering the first PDF…',
    done: 'Opening the PDF…',
    failed: 'No PDF yet. See the problems below the editor.',
} satisfies Record<PreviewProps['status'], string>

export function Preview({ pdfUrl, status }: PreviewProps) {
    return (
        <section className="min-h-[60vh] bg-gray-100 lg:min-h-0 dark:bg-gray-900">
            {pdfUrl === undefined ? (
                <p className="p-6 text-sm text-gray-500 dark:text-gray-400">
                    {noPdfMessage[status]}
                </p>
            ) : (
                <iframe
                    key={pdfUrl}
                    src={pdfUrl}
                    title="PDF preview"
                    className="h-full w-full border-0"
                />
            )}
        </section>
    )
}
