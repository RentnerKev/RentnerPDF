/** @jsxImportSource react */
// The route that the live preview calls, as a web standard handler.

// #region route
import { previewResponse } from '@rentnerkev/pdf/react'
import { type Draft, Invoice } from './invoice.tsx'

/** The draft comes from the browser, so the route checks it. */
function isDraft(input: unknown): input is Draft {
    return (
        typeof input === 'object' &&
        input !== null &&
        'number' in input &&
        typeof input.number === 'string' &&
        'customer' in input &&
        typeof input.customer === 'string'
    )
}

// Check the session here, as in the route of the PDF.
export function POST(request: Request): Promise<Response> {
    return previewResponse(request, (input) =>
        isDraft(input) ? (
            <Invoice {...input} />
        ) : (
            new Response('Invalid invoice', { status: 400 })
        ),
    )
}
// #endregion route
