/** @jsxImportSource react */
import type { PreviewProps } from '../Types/playground.ts'

export function Preview({ pdfUrl, status }: PreviewProps) {
    return (
        <section className="min-h-[60vh] bg-gray-100 lg:min-h-0 dark:bg-gray-900">
            {pdfUrl === undefined ? (
                <p className="p-6 text-sm text-gray-500 dark:text-gray-400">
                    {status === 'failed'
                        ? 'No PDF yet: see the problems below the editor.'
                        : 'Rendering the first PDF…'}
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
