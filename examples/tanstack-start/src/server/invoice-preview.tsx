import '../pdf.config.ts'
import { previewResponse } from '@rentnerkev/pdf/react'
import { Invoice } from '../pdf/invoice.tsx'
import { invoiceDraft } from '../pdf/invoice-draft.ts'

/** Lays out the pages of the posted draft that the preview asks for. */
export function invoicePreview(request: Request): Promise<Response> {
    return previewResponse(request, (draft) => <Invoice {...draft} />, {
        schema: invoiceDraft,
    })
}
