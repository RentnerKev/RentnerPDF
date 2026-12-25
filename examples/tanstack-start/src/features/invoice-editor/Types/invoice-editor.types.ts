import type { PdfPreviewElement } from '@rentnerkev/pdf/react'
import type { RefObject } from 'react'
import type { InvoiceDraft } from '../../../pdf/invoice-draft.ts'

export interface InvoiceEditorLogicResult {
    readonly state: {
        readonly draft: InvoiceDraft
    }
    readonly handler: {
        readonly handleChange: (change: Partial<InvoiceDraft>) => void
        readonly handleItemChange: (
            index: number,
            change: Partial<InvoiceDraft['items'][number]>,
        ) => void
        readonly handleAddItem: () => void
        readonly handleElementClick: (element: PdfPreviewElement) => void
    }
    readonly refs: {
        readonly form: RefObject<HTMLFormElement | null>
    }
}
