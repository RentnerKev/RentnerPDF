// The `workerd` entry (Cloudflare Workers): the root API, with its own
// createEngine(), exportPages(), mergePdfs() and getInvoiceFile() (the last
// three on an engine without fonts), and functions that render with the fonts
// of configurePdf() or explain that they need some.
import { expect, test } from 'bun:test'
import { spawnSync } from 'node:child_process'
import { fileURLToPath } from 'node:url'

const noDefaultEngine =
    'In Cloudflare Workers, a render needs your fonts, because a Worker cannot read the bundled ones. Call configurePdf({ fonts, defaultFont: false }) once, or create an engine with createEngine({ fonts, defaultFont: false }) and pass it as the option engine'

const noFontFiles =
    'TypeError: fonts[1] is a path, but there are no files here, as in a Cloudflare Worker: pass the bytes of the font (import it as a Data module) or its https: URL'

test('the workerd entry renders on the bundled module', () => {
    const run = spawnSync(
        process.execPath,
        [fileURLToPath(new URL('./workerd.child.ts', import.meta.url))],
        { encoding: 'utf8', timeout: 120_000 },
    )
    expect(run.stderr).toBe('')
    expect(JSON.parse(run.stdout)).toEqual({
        // createEngine() instantiates the module again after a failure.
        first: 'passing failure',
        backend: 'wasm',
        rendered: true,
        fetches: 2,
        // The root functions on existing PDFs need no fonts, which a Worker
        // cannot read.
        invoice: ['factur-x.xml', '<x/>'],
        received: ['RE-2026-0042', `TypeError: ${noDefaultEngine}`],
        unsupported: 'UNSUPPORTED',
        receivedPdf: true,
        exported: true,
        merged: true,
        // Every root function that renders says the same without an engine.
        withoutEngine: [`TypeError: ${noDefaultEngine}`],
        answered: true,
        previewed: true,
        invoiceView: true,
        limited:
            'RentnerPdfError: the new PDF has more than 1 pages (maxPages)',
        // The functions that need no fonts ask for none.
        limitedWithoutFonts:
            'RentnerPdfError: the new PDF has more than 1 pages (maxPages)',
        exportedWithoutFonts: true,
        withoutFonts:
            'TypeError: In Cloudflare Workers, pass fonts and defaultFont: false (or an assetBaseUrl that serves fonts/): a Worker cannot read the bundled fonts',
        withPath: [noFontFiles, noFontFiles],
        withFile:
            'RentnerPdfError: image src: file() needs the disk of a server, which a browser and a Cloudflare Worker do not have: import or fetch logo.png and pass its bytes or a data URL (at pages[0].children[0].src)',
        configured: [true, true, true],
    })
})

// These come from the root API. A bundler that finds no use of the entry's
// own functions drops the entry with its setup, unless `sideEffects` of the
// package names it.
test.each(['render', 'pdfResponse', 'readXmlInvoice'])(
    'a bundled Worker that only uses %s() keeps the setup of the entry',
    async (symbol) => {
        const entry = fileURLToPath(
            new URL('../../../dist/workerd.js', import.meta.url),
        )
        const build = await Bun.build({
            entrypoints: ['worker.ts'],
            external: ['*?module'],
            plugins: [
                {
                    name: 'worker',
                    setup(builder) {
                        builder.onResolve(
                            { filter: /^worker\.ts$/ },
                            ({ path }) => ({ path, namespace: 'worker' }),
                        )
                        builder.onLoad(
                            { filter: /.*/, namespace: 'worker' },
                            () => ({
                                contents: `export { ${symbol} } from ${JSON.stringify(entry)}`,
                                loader: 'ts',
                            }),
                        )
                    },
                },
            ],
        })
        const code = await build.outputs[0]?.text()
        expect(code).toContain(noDefaultEngine)
        expect(code).toMatch(/^useBundledInvoiceWasm\(/m)
    },
)
