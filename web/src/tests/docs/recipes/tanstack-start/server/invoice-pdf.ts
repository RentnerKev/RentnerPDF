// `src/server/invoice-pdf.ts` of the TanStack Start recipe.

// #region response
import { pdfResponse } from '@rentnerkev/pdf/react'
import { createElement } from 'react'
import { loadInvoice } from '../pdf/invoice-data.ts'
import { InvoiceDocument } from '../pdf/invoice.tsx'
import { pdfEngine } from './pdf-engine.ts'

export async function invoicePdfResponse(
    request: Request,
    number: string,
): Promise<Response> {
    return pdfResponse(
        request,
        createElement(InvoiceDocument, { invoice: loadInvoice(number) }),
        {
            engine: await pdfEngine(),
            filename: `${number}.pdf`,
            timeoutMs: 10_000,
        },
    )
}
// #endregion response
