// `src/server/invoice-pdf.ts` of the TanStack Start recipe.

// #region response
import { renderToPdf } from '@rentnerkev/pdf/react'
import { createElement } from 'react'
import { loadInvoice } from '../pdf/invoice-data.ts'
import { InvoiceDocument } from '../pdf/invoice.tsx'
import { pdfEngine } from './pdf-engine.ts'

export async function invoicePdfResponse(number: string): Promise<Response> {
    const pdf = await renderToPdf(
        createElement(InvoiceDocument, { invoice: loadInvoice(number) }),
        { engine: await pdfEngine(), timeoutMs: 10_000 },
    )
    return new Response(pdf, {
        headers: {
            'content-type': 'application/pdf',
            'content-disposition': `inline; filename="${number}.pdf"`,
        },
    })
}
// #endregion response
