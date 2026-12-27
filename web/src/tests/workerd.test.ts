// The `workerd` entry (Cloudflare Workers): the root API, with its own
// createEngine(), exportPages(), mergePdfs() and getInvoiceFile() (the last
// three on an engine without fonts), and a default engine that explains why
// a Worker has none.
import { expect, test } from 'bun:test'
import { spawnSync } from 'node:child_process'
import { fileURLToPath } from 'node:url'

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
        exported: true,
        merged: true,
        // Every root function that renders says the same without an engine.
        withoutEngine: [
            'TypeError: In Cloudflare Workers, there is no default engine: a Worker cannot read the bundled fonts. Create one with createEngine({ fonts, defaultFont: false }) and call its methods, or pass it as the option engine',
        ],
        answered: true,
        invoiceView: true,
    })
})
