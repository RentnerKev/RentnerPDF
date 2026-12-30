// Run by workerd.test.ts in a process of its own: the entry changes the
// default engine of its realm, whose WebAssembly engine is not loaded yet.
// The first instantiation of the bundled module fails once, and
// createEngine() is called again.
import { readFileSync } from 'node:fs'
import { fixture, notoSans } from './fixtures.ts'
import { settle } from './settle.ts'

const module = readFileSync(
    new URL('../wasm/pkg/rentnerpdf_wasm_bg.wasm', import.meta.url),
)
// Bun imports the `.wasm?module` file as its path, which the glue fetches;
// a Worker gets a compiled module. The first fetch fails, like a passing
// failure of a Worker's instantiation.
let fetches = 0
globalThis.fetch = (async () => {
    fetches += 1
    if (fetches === 1) throw new Error('passing failure')
    return new Response(module, {
        headers: { 'Content-Type': 'application/wasm' },
    })
}) as unknown as typeof fetch

const {
    configurePdf,
    createEngine,
    document,
    exportPages,
    file,
    getInvoiceFile,
    image,
    mergePdfs,
    openInvoice,
    page,
    pdfResponse,
    previewResponse,
    render,
    renderDetailed,
    renderPreview,
    renderToStream,
    renderXmlInvoice,
    text,
} = await import('../workerd.ts')
const options = { fonts: [notoSans], defaultFont: false }
const first = await createEngine(options).then(
    () => 'created',
    (error: unknown) => (error instanceof Error ? error.message : 'unknown'),
)
const engine = await createEngine(options)
const pdf = await engine.render(document({}, [page({}, [text('Hello')])]))
const invoicePdf = await engine.render(
    document(
        {
            attachments: [
                { name: 'factur-x.xml', src: '<x/>', mimeType: 'text/xml' },
            ],
        },
        [page({}, [text('Invoice')])],
    ),
)
// The root functions that render need fonts in a Worker: from an engine,
// where they take one, or from configurePdf().
const label = document({}, [page({}, [text('Hello')])])
const request = new Request('http://localhost/label.pdf')
const xml = fixture('zugferd/factur-x.xml')
const fileName = 'factur-x.xml'
const withoutEngine = await Promise.all(
    [
        render(label),
        renderDetailed(label),
        renderPreview(label),
        new Response(renderToStream(label)).bytes(),
        pdfResponse(request, label),
        renderXmlInvoice(xml, { fileName }),
    ].map(async (rendering) => String(await settle(rendering))),
)
const response = await pdfResponse(request, label, { engine })
const answered = isPdf(await response.bytes())
const preview = await previewResponse(
    new Request(request.url, {
        method: 'POST',
        body: JSON.stringify({ input: {}, request: '' }),
    }),
    () => label,
    { engine },
)
const previewed = (await preview.text()).startsWith('RPDL')
const invoiceView = isPdf(await renderXmlInvoice(xml, { fileName, engine }))
const received = await openInvoice(xml, { fileName })
if (!received.invoice) throw new Error(received.message)
const receivedPdf = isPdf(await received.toPdf({ engine }))
await engine.close()
// The root functions on existing PDFs need no fonts: they run on the
// bundled module without any.
const invoice = await getInvoiceFile(invoicePdf)
const receivedView = String(await settle(received.toPdf()))
const unsupported = (await openInvoice(invoicePdf)).code
const exported = await exportPages(invoicePdf, { pages: [0] })
const merged = await mergePdfs([pdf, exported])
// With configurePdf(), all of them use its options.
configurePdf({ defaultFont: false, limits: { maxPages: 1 } })
const limited = String(await settle(mergePdfs([pdf, pdf])))
// Without fonts, they still work.
configurePdf({ limits: { maxPages: 1 } })
const limitedWithoutFonts = String(await settle(mergePdfs([pdf, pdf])))
const exportedWithoutFonts = isPdf(await exportPages(pdf, { pages: [0] }))
configurePdf({})
const withoutFonts = String(await settle(render(label)))
// A path fails, also where `nodejs_compat` gives the Worker files.
const path = { ...options, fonts: [notoSans, 'fonts/Brand.ttf'] }
const withPath = [String(await settle(createEngine(path)))]
configurePdf(path)
withPath.push(String(await settle(render(label))))
configurePdf({ ...options, browser: { fonts: ['/fonts/Brand.woff2'] } })
const picture = document({}, [page({}, [image({ src: file('logo.png') })])])
const withFile = String(await settle(render(picture)))
const configured = [
    await render(label),
    await pdfResponse(request, label).then((answer) => answer.bytes()),
    await mergePdfs([pdf, pdf]),
].map(isPdf)
function isPdf(bytes: Uint8Array) {
    return new TextDecoder().decode(bytes.subarray(0, 5)) === '%PDF-'
}
console.log(
    JSON.stringify({
        first,
        backend: engine.backend,
        rendered: pdf.byteLength > 0,
        fetches,
        invoice: invoice && [
            invoice.name,
            new TextDecoder().decode(invoice.xml),
        ],
        received: [received.invoice.number, receivedView],
        unsupported,
        receivedPdf,
        exported: isPdf(exported),
        merged: isPdf(merged),
        withoutEngine: [...new Set(withoutEngine)],
        answered,
        previewed,
        invoiceView,
        limited,
        limitedWithoutFonts,
        exportedWithoutFonts,
        withoutFonts,
        withPath,
        withFile,
        configured,
    }),
)
