import '@/pdf.config'
import { previewResponse } from '@rentnerkev/pdf/react'
import { Invoice } from '@/pdf/invoice'
import { invoiceDraft } from '@/pdf/invoice-draft'

// In your app, check the session and limit the rate of requests here.
export async function POST(request: Request): Promise<Response> {
    return previewResponse(request, (draft) => <Invoice {...draft} />, {
        schema: invoiceDraft,
    })
}
