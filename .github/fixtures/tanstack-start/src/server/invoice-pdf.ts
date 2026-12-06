import { createEngine, themeFromCss, type Engine } from '@rentnerkev/pdf'
import { renderToPdfDetailed } from '@rentnerkev/pdf/react'
import { createElement } from 'react'
import { InvoiceDocument } from '../pdf/invoice.tsx'
import { loadInvoice } from '../pdf/invoice-data.ts'
// The app's tokens, read at build time: the server output needs no CSS files.
import appCss from '../styles.css?raw'

type Backend = 'auto' | 'wasm'

const engines = new Map<Backend, Promise<Engine>>()

/** Reuses each backend's engine, fonts, theme and caches. */
function pdfEngine(backend: Backend): Promise<Engine> {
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

/** Renders the invoice and answers with the PDF. */
export async function invoicePdfResponse(
    number: string,
    backend: Backend = 'auto',
): Promise<Response> {
    const current = await pdfEngine(backend)
    const result = await renderToPdfDetailed(
        createElement(InvoiceDocument, { invoice: loadInvoice(number) }),
        { engine: current, timeoutMs: 10_000 },
    )
    return new Response(result.pdf, {
        headers: {
            'content-type': 'application/pdf',
            'content-disposition': `inline; filename="${number}.pdf"`,
            // Read by the consumer check.
            'x-pdf-backend': current.backend,
            'x-pdf-pages': String(result.pageCount),
            'x-pdf-warnings': String(
                result.warnings.length + current.themeWarnings.length,
            ),
        },
    })
}
