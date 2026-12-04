/** @jsxImportSource @rentnerkev/pdf */
// A Cloudflare Worker that renders PDFs. Wrangler resolves
// `@rentnerkev/pdf` through its `workerd` export condition, which bundles
// the WebAssembly engine; the fonts arrive as Data modules.
import { createEngine, type Engine } from '@rentnerkev/pdf'
import bold from '@rentnerkev/pdf/fonts/NotoSans-Bold.ttf'
import regular from '@rentnerkev/pdf/fonts/NotoSans-Regular.ttf'
import { Invoice } from './invoice.tsx'

let engine: Promise<Engine> | undefined

/** One engine per Worker isolate, reused for every request. */
function pdfEngine(): Promise<Engine> {
    engine ??= createEngine({ defaultFont: false, fonts: [regular, bold] })
    return engine
}

async function invoice(): Promise<Response> {
    const pdf = await pdfEngine()
    const result = await pdf.renderDetailed(<Invoice number="RE-1001" />, {
        signal: AbortSignal.timeout(10_000),
    })
    // The consumer check reads these headers.
    return new Response(result.pdf, {
        headers: {
            'content-type': 'application/pdf',
            'content-disposition': 'inline; filename="RE-1001.pdf"',
            'x-pdf-backend': pdf.backend,
            'x-pdf-pages': String(result.pageCount),
            'x-pdf-warnings': String(
                result.warnings.length + pdf.themeWarnings.length,
            ),
        },
    })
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
            case '/default-font':
                return defaultFont()
            default:
                return new Response('Not found', { status: 404 })
        }
    },
}
