// Spike D: runs the krilla spike compiled to WebAssembly and writes its PDFs.
// Usage: bun web/spikes/krilla/wasm-smoke.ts <wasm-bindgen out dir> <output dir>
import { mkdirSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { pathToFileURL } from 'node:url'

interface SpikeModule {
    facturxInvoice(): Uint8Array
    textDocument(pages: number): Uint8Array
}

const [bindings, output] = process.argv.slice(2)
if (!bindings || !output)
    throw new Error('usage: wasm-smoke.ts <bindings dir> <output dir>')
const spike = (await import(
    pathToFileURL(resolve(bindings, 'krilla_spike.js')).href
)) as SpikeModule
mkdirSync(output, { recursive: true })

const invoiceStart = performance.now()
const invoice = spike.facturxInvoice()
const invoiceMillis = performance.now() - invoiceStart
writeFileSync(join(output, 'facturx-invoice-wasm.pdf'), invoice)

const pagesStart = performance.now()
const pages = spike.textDocument(1000)
const pagesMillis = performance.now() - pagesStart
writeFileSync(join(output, 'pages-1000-wasm.pdf'), pages)

console.log(
    JSON.stringify({
        runtime:
            typeof Bun === 'undefined'
                ? `node ${process.version}`
                : `bun ${Bun.version}`,
        invoiceBytes: invoice.length,
        invoiceMillis: Math.round(invoiceMillis),
        pages1000Bytes: pages.length,
        pages1000Millis: Math.round(pagesMillis),
    }),
)
