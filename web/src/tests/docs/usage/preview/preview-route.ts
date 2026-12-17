// The route that the live preview calls, as a web standard handler.
import { renderPreview } from '@rentnerkev/pdf'
import { invoiceDocument, type Draft } from './invoice-document.ts'

interface PreviewBody {
    readonly draft: Draft
    readonly request: string
}

// Check the session and the draft here, as in the route of the PDF.
export async function POST(httpRequest: Request): Promise<Response> {
    const { draft, request } = (await httpRequest.json()) as PreviewBody
    const preview = await renderPreview(invoiceDocument(draft), {
        request,
        signal: httpRequest.signal,
    })
    return new Response(preview)
}
