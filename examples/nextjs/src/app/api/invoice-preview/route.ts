import '@/pdf.config'
import { previewResponse } from '@rentnerkev/pdf'
import { invoiceDocument } from '@/pdf/invoice-document'
import { invoiceDraft } from '@/pdf/invoice-draft'

// In your app, check the session and limit the rate of requests here.
export async function POST(request: Request): Promise<Response> {
    return previewResponse(request, (input) => {
        const draft = invoiceDraft.safeParse(input)
        return draft.success
            ? invoiceDocument(draft.data)
            : new Response('Invalid invoice', { status: 400 })
    })
}
