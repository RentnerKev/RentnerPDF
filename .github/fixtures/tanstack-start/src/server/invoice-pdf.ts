import { createEngine, themeFromCss, type Engine } from '@rentnerkev/pdf'
import { renderToPdfDetailed } from '@rentnerkev/pdf/react'
import { createElement } from 'react'
import { InvoiceDocument } from '../pdf/invoice.tsx'
import { loadInvoice } from '../pdf/invoice-data.ts'
// The app's tokens, read at build time: the server output needs no CSS files.
import appCss from '../styles.css?raw'

let engine: Promise<Engine> | undefined

/** One engine per server process; fonts, theme and caches are reused. */
const pdfEngine = (): Promise<Engine> =>
    (engine ??= createEngine({
        theme: themeFromCss(appCss, { source: 'src/styles.css' }),
    }))

/** Renders the invoice and answers with the PDF. */
export async function invoicePdfResponse(number: string): Promise<Response> {
    const current = await pdfEngine()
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
