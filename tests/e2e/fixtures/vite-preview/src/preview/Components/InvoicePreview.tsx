import type { RenderInput } from '@rentnerkev/pdf'
import { PdfPreview } from '@rentnerkev/pdf/react'
import { errorText } from '../error-text.ts'
import { loggedEngine } from '../renderer-log.ts'

const previewEngine = loggedEngine('preview')

interface InvoicePreviewProps {
    readonly document: RenderInput
    readonly onError: (error: unknown) => void
}

/** The pages of the document; they stay while newer ones render. */
export function InvoicePreview({ document, onError }: InvoicePreviewProps) {
    return (
        <PdfPreview
            document={document}
            engine={previewEngine}
            title="Invoice preview"
            className="preview"
            fallback={<p data-testid="fallback">Rendering …</p>}
            error={(error) => <p role="alert">{errorText(error)}</p>}
            onError={onError}
        />
    )
}
