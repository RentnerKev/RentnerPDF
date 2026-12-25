import { createEngine, type Engine } from '@rentnerkev/pdf'
import { z } from 'zod'
import { invoiceDocument } from '@/pdf/invoice-document'
import { invoiceDraft } from '@/pdf/invoice-draft'

const previewBody = z.object({ draft: invoiceDraft, request: z.string() })

// One engine per server process, shared by all requests.
let engine: Promise<Engine> | undefined
function pdfEngine(): Promise<Engine> {
    return (engine ??= createEngine({ limits: { maxPages: 50 } }))
}

// In your app, check the session and limit the rate of requests here.
export async function POST(httpRequest: Request): Promise<Response> {
    const json: unknown = await httpRequest.json().catch(() => undefined)
    const body = previewBody.safeParse(json)
    if (!body.success) return new Response('Invalid invoice', { status: 400 })

    const { draft, request } = body.data
    const pdf = await pdfEngine()
    const preview = await pdf.renderPreview(invoiceDocument(draft), {
        request,
        signal: httpRequest.signal,
    })
    // A draft can hold personal data, so nothing may cache its pages.
    return new Response(preview, { headers: { 'cache-control': 'no-store' } })
}
