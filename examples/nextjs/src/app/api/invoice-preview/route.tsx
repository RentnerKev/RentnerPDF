import '@/pdf.config'
import { previewResponse } from '@rentnerkev/pdf/react'
import { Invoice } from '@/pdf/invoice'
import { invoiceDraft } from '@/pdf/invoice-draft'

// In your app, check the session and limit the rate of requests here.
export async function POST(request: Request): Promise<Response> {
    return previewResponse(request, (input) => {
        const draft = invoiceDraft.safeParse(input)
        return draft.success ? (
            <Invoice {...draft.data} />
        ) : (
            new Response('Invalid invoice', { status: 400 })
        )
    })
}
