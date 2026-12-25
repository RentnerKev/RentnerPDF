// Where the full validation of generated invoice XML runs (#376), with the
// compiled package (`dist/`, built by `bun run build`) in Node.js: at once
// on the first synchronous output, with the native addon or the module's
// file, and in a realm that reads no files, like a browser, only once
// `loadInvoiceValidation()` has resolved. Cloudflare Workers are checked by
// `tests/e2e/scripts/workerd-smoke.ts`.
import { describe, expect, test } from 'bun:test'
import { spawnSync } from 'node:child_process'
import { fileURLToPath } from 'node:url'

const entry = new URL('../../../../dist/index.js', import.meta.url)
const invoiceWasm = fileURLToPath(
    new URL(
        '../../../../dist/wasm/pkg/rentnerpdf_invoice.wasm',
        import.meta.url,
    ),
)

/** An invoice whose buyer lives in country ZZ: BR-CL-14. Placeholder data. */
const input = {
    number: 'INV-2026-376',
    issueDate: '2026-12-01',
    dueDate: '2026-12-15',
    currency: 'EUR',
    seller: {
        name: 'Example Seller',
        address: { city: 'Berlin', postalCode: '10115', countryCode: 'DE' },
        vatId: 'DE123456789',
    },
    buyer: {
        name: 'Example Buyer',
        address: { city: 'Hamburg', postalCode: '20095', countryCode: 'ZZ' },
    },
    lines: [
        {
            name: 'Consulting',
            unitCode: 'HUR',
            quantity: '1',
            unitPrice: '100.00',
            tax: { category: 'S', rate: '19' },
        },
    ],
}

/** The prelude of a child script: the package, the invoice and checks. */
function prelude(setup: string): string {
    return `
import assert from 'node:assert/strict'
${setup}
const pdf = await import(${JSON.stringify(entry.href)})
const invoice = pdf.createInvoice(${JSON.stringify(input)})
const write = () => pdf.invoiceToXml(invoice, { format: 'factur-x' })
const full = (error) =>
    error.code === 'INVOICE_INVALID' &&
    error.details.rule === 'BR-CL-14' &&
    error.details.validation === 'full'
const document = pdf.createElement(
    pdf.Document,
    { title: 'Invoice', creationDate: '2026-12-01T09:30:00+01:00', eInvoice: { invoice, profile: 'EN 16931' } },
    pdf.createElement(pdf.Page, {}, pdf.createElement(pdf.Text, {}, 'Invoice')),
)
`
}

/** Runs `script` as an ES module in Node.js. */
function runNode(script: string) {
    return spawnSync(
        'node',
        ['--input-type=module', '--eval', script, invoiceWasm],
        {
            encoding: 'utf8',
            timeout: 30_000,
        },
    )
}

describe('the full validation of generated XML in Node.js', () => {
    test('validates the first synchronous output at once', () => {
        const run = runNode(`${prelude('')}
assert.throws(write, full)
assert.throws(() => pdf.renderToIrSync(document), full)
await assert.rejects(pdf.renderToIr(document), full)
`)
        expect(run.stderr).toBe('')
        expect(run.status).toBe(0)
    })

    test('instantiates the module from its file without the addon', () => {
        const run = runNode(`${prelude(`
const builtin = process.getBuiltinModule
process.getBuiltinModule = (name) => (name === 'module' ? undefined : builtin(name))
`)}
assert.throws(write, full)
`)
        expect(run.stderr).toBe('')
        expect(run.status).toBe(0)
    })

    test('waits for loadInvoiceValidation() in a realm that reads no files', () => {
        // No addon and no file reads, like a browser; the module comes over
        // HTTP from an assetBaseUrl.
        const run = runNode(`
import { createServer } from 'node:http'
import { readFileSync } from 'node:fs'
const wasm = readFileSync(process.argv[1])
const server = createServer((request, response) => {
    if (request.url !== '/assets/wasm/pkg/rentnerpdf_invoice.wasm') {
        response.writeHead(404).end()
        return
    }
    response.writeHead(200, { 'content-type': 'application/wasm' }).end(wasm)
})
await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve))
const assetBaseUrl = \`http://127.0.0.1:\${server.address().port}/assets/\`
${prelude('process.getBuiltinModule = undefined')}
// Before the module has loaded: the basic rules, which the invoice passes.
assert.match(write(), /^<\\?xml/)
assert.ok(pdf.renderToIrSync(document))
// The package's own module is a file this realm cannot read.
assert.ok(await pdf.renderToIr(document))
await assert.rejects(pdf.loadInvoiceValidation({ assetBaseUrl: \`\${assetBaseUrl}missing/\` }))
assert.match(write(), /^<\\?xml/)
await pdf.loadInvoiceValidation({ assetBaseUrl })
assert.throws(write, full)
assert.throws(() => pdf.renderToIrSync(document), full)
await assert.rejects(pdf.renderToIr(document), full)
server.close()
`)
        expect(run.stderr).toBe('')
        expect(run.status).toBe(0)
    })
})
