import { createEngine, previewResponse, type Engine } from '@rentnerkev/pdf'
import { invoiceDocument } from '../pdf/invoice-document.ts'
import { invoiceDraft } from '../pdf/invoice-draft.ts'

// One engine per server process, shared by all requests.
let engine: Promise<Engine> | undefined
function pdfEngine(): Promise<Engine> {
    return (engine ??= createEngine({ limits: { maxPages: 50 } }))
}

/** Lays out the pages of the posted draft that the preview asks for. */
export async function invoicePreview(request: Request): Promise<Response> {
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
