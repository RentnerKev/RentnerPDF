/** @jsxImportSource react */
// The route that the live preview calls, as a web standard handler.

// #region route
import { previewResponse } from '@rentnerkev/pdf/react'
import { Invoice } from './invoice.tsx'
import { invoiceDraft } from './invoice-draft.ts'

// Check the session here, as in the route of the PDF.
export function POST(request: Request): Promise<Response> {
    return previewResponse(request, (draft) => <Invoice {...draft} />, {
        schema: invoiceDraft,
    })
}
// #endregion route
