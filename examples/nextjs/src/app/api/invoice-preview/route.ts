import { createEngine, previewResponse, type Engine } from '@rentnerkev/pdf'
import { invoiceDocument } from '@/pdf/invoice-document'
import { invoiceDraft } from '@/pdf/invoice-draft'

// One engine per server process, shared by all requests.
let engine: Promise<Engine> | undefined
function pdfEngine(): Promise<Engine> {
    return (engine ??= createEngine({ limits: { maxPages: 50 } }))
}

// In your app, check the session and limit the rate of requests here.
export async function POST(request: Request): Promise<Response> {
    return previewResponse(
        request,
        (input) => {
            const draft = invoiceDraft.safeParse(input)
            return draft.success
                ? invoiceDocument(draft.data)
                : new Response('Invalid invoice', { status: 400 })
        },
        { engine: await pdfEngine() },
    )
}
