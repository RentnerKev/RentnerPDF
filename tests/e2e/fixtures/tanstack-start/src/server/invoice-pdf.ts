import { createEngine, themeFromCss, type Engine } from '@rentnerkev/pdf'
import { pdfResponse, renderToPdfDetailed } from '@rentnerkev/pdf/react'
import { createElement } from 'react'
import { InvoiceDocument } from '../pdf/invoice.tsx'
import { loadInvoice } from '../pdf/invoice-data.ts'
// The app's tokens, read at build time: the server output needs no CSS files.
import appCss from '../styles.css?raw'

type Backend = 'auto' | 'wasm'

const engines = new Map<Backend, Promise<Engine>>()

/** Reuses each backend's engine, fonts, theme and caches. */
export function pdfEngine(backend: Backend): Promise<Engine> {
    let engine = engines.get(backend)
    if (engine === undefined) {
        engine = createEngine({
            backend,
            theme: themeFromCss(appCss, { source: 'src/styles.css' }),
        })
        engines.set(backend, engine)
    }
    return engine
}

/** Answers a request with the PDF of the invoice. */
export async function invoicePdfResponse(
    request: Request,
    number: string,
): Promise<Response> {
    return pdfResponse(
        request,
        createElement(InvoiceDocument, { invoice: loadInvoice(number) }),
        {
            engine: await pdfEngine('auto'),
            filename: `${number}.pdf`,
            timeoutMs: 10_000,
        },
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
