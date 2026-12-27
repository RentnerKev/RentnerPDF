// The route that the live preview calls, as a web standard handler.
import { previewResponse } from '@rentnerkev/pdf'
import { invoiceDocument, isDraft } from './invoice-document.ts'

// Check the session here, as in the route of the PDF.
export function POST(request: Request): Promise<Response> {
    return previewResponse(request, (input) =>
        isDraft(input)
            ? invoiceDocument(input)
            : new Response('Invalid invoice', { status: 400 }),
    )
}
