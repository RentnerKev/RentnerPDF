import type { RenderInput } from '@rentnerkev/pdf'
import { PdfPreview } from '@rentnerkev/pdf/react'
import { loggedEngine } from '../renderer-log.ts'

const previewEngine = loggedEngine('preview')

/** The browser's PDF viewer; the previous PDF stays while a newer renders. */
export function InvoicePreview({ document }: { document: RenderInput }) {
    return (
        <PdfPreview
            document={document}
            engine={previewEngine}
            title="Invoice preview"
            className="preview"
            fallback={<p data-testid="fallback">Rendering …</p>}
        />
    )
}
