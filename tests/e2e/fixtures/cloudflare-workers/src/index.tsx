// A Cloudflare Worker that renders PDFs. Wrangler resolves
// `@rentnerkev/pdf` through its `workerd` export condition, which bundles
// the WebAssembly engine; the fonts arrive as Data modules.
import {
    configurePdf,
    createEngine,
    type Engine,
    pdfResponse,
    renderXmlInvoice,
} from '@rentnerkev/pdf'
import bold from '@rentnerkev/pdf/fonts/NotoSans-Bold.ttf'
import regular from '@rentnerkev/pdf/fonts/NotoSans-Regular.ttf'
import { generatedInvoice } from './generated-invoice.ts'
import { Invoice } from './invoice.tsx'
import { invoiceFile } from './invoice-file.tsx'
import { invoiceXml } from './xml-invoice.ts'

const options = { defaultFont: false, fonts: [regular, bold] }
// For the renders without an engine, as in the recipe.
configurePdf(options)

let engine: Promise<Engine> | undefined

/** An own engine for the responses that say more about it. */
function pdfEngine(): Promise<Engine> {
    engine ??= createEngine(options)
    return engine
}

async function invoice(): Promise<Response> {
    const pdf = await pdfEngine()
    const result = await pdf.renderDetailed(<Invoice number="RE-1001" />, {
        signal: AbortSignal.timeout(10_000),
    })
    // The consumer check reads these headers.
    return pdfResponse(result.pdf, {
        filename: 'RE-1001.pdf',
        headers: {
            'x-pdf-backend': pdf.backend,
            'x-pdf-pages': String(result.pageCount),
            'x-pdf-warnings': String(
                result.warnings.length + pdf.themeWarnings.length,
            ),
        },
    })
}

/** The invoice as the plain answer to a request. */
function answer(request: Request): Promise<Response> {
    return pdfResponse(request, <Invoice number="RE-1001" />, {
        filename: 'RE-1001.pdf',
        timeoutMs: 10_000,
    })
}

/** A PDF view of invoice XML, rendered with the Worker's engine. */
async function xmlInvoice(): Promise<Response> {
    const pdf = await pdfEngine()
    const bytes = await renderXmlInvoice(invoiceXml, {
        fileName: 'RE-1002.xml',
        engine: pdf,
        signal: AbortSignal.timeout(10_000),
    })
    return pdfResponse(bytes, { headers: { 'x-pdf-backend': pdf.backend } })
}

/** createEngine() with the bundled fonts must say what to pass instead. */
async function defaultFont(): Promise<Response> {
    try {
        await createEngine()
    } catch (error) {
        if (error instanceof TypeError) return new Response(error.message)
        throw error
    }
    return new Response('createEngine() accepted the bundled fonts', {
        status: 500,
    })
}

export default {
    fetch(request: Request): Promise<Response> | Response {
        switch (new URL(request.url).pathname) {
            case '/invoice.pdf':
                return invoice()
            case '/answer.pdf':
                return answer(request)
            case '/xml-invoice.pdf':
                return xmlInvoice()
            case '/default-font':
                return defaultFont()
            case '/generated-invoice':
                return generatedInvoice()
            case '/invoice-file':
                return pdfEngine().then(invoiceFile)
            default:
                return new Response('Not found', { status: 404 })
        }
    },
}
