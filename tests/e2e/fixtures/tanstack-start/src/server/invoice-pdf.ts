import { createEngine, type Engine } from '@rentnerkev/pdf'
import { pdfResponse, renderToPdfDetailed } from '@rentnerkev/pdf/react'
import { createElement } from 'react'
import { InvoiceDocument } from '../pdf/invoice.tsx'
import { loadInvoice } from '../pdf/invoice-data.ts'
import { theme } from '../pdf.config.ts'

type Backend = 'auto' | 'wasm'

const engines = new Map<Backend, Promise<Engine>>()

/** Reuses each backend's engine, fonts, theme and caches. */
export function pdfEngine(backend: Backend): Promise<Engine> {
    let engine = engines.get(backend)
    if (engine === undefined) {
        engine = createEngine({ backend, theme })
        engines.set(backend, engine)
    }
    return engine
}

/** Answers a request with the PDF of the invoice. */
export function invoicePdfResponse(
    request: Request,
    number: string,
): Promise<Response> {
    return pdfResponse(
        request,
        createElement(InvoiceDocument, { invoice: loadInvoice(number) }),
        { filename: `${number}.pdf`, timeoutMs: 10_000 },
    )
}

/** Answers with the PDF and what the consumer check reads about it. */
export async function checkedInvoicePdf(
    number: string,
    backend: Backend,
): Promise<Response> {
    const current = await pdfEngine(backend)
    const result = await renderToPdfDetailed(
        createElement(InvoiceDocument, { invoice: loadInvoice(number) }),
        { engine: current, timeoutMs: 10_000 },
    )
    return pdfResponse(result.pdf, {
        filename: `${number}.pdf`,
        headers: {
            'x-pdf-backend': current.backend,
            'x-pdf-pages': String(result.pageCount),
            'x-pdf-warnings': String(
                result.warnings.length + current.themeWarnings.length,
            ),
        },
    })
}
