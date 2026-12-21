// The `workerd` entry (Cloudflare Workers): the root API, with its own
// createEngine(), exportPages(), mergePdfs() and getInvoiceFile() (the last
// three on an engine without fonts), and a render() and renderXmlInvoice()
// that explain why they have no default engine.
import { describe, expect, test } from 'bun:test'
import { spawnSync } from 'node:child_process'
import { fileURLToPath } from 'node:url'
import {
    document,
    exportPages as rootExportPages,
    getInvoiceFile as rootGetInvoiceFile,
    mergePdfs as rootMergePdfs,
    page,
    render as rootRender,
    renderXmlInvoice as rootRenderXmlInvoice,
    text,
} from '../index.ts'
import { fixture } from './fixtures.ts'
import * as workerd from '../workerd.ts'
import { settle } from './settle.ts'

describe('workerd entry', () => {
    test('createEngine() instantiates the bundled module again after a failure', () => {
        // The root functions on existing PDFs run on the bundled module as
        // well, without the fonts that a Worker cannot read.
        const run = spawnSync(
            process.execPath,
            [fileURLToPath(new URL('./workerd.child.ts', import.meta.url))],
            { encoding: 'utf8', timeout: 120_000 },
        )
        expect(run.stderr).toBe('')
        expect(JSON.parse(run.stdout)).toEqual({
            first: 'passing failure',
            backend: 'wasm',
            rendered: true,
            fetches: 2,
            invoice: ['factur-x.xml', '<x/>'],
            exported: true,
            merged: true,
        })
        expect(workerd.exportPages).not.toBe(rootExportPages)
        expect(workerd.mergePdfs).not.toBe(rootMergePdfs)
        expect(workerd.getInvoiceFile).not.toBe(rootGetInvoiceFile)
    })

    test('render() rejects with a TypeError that points to createEngine()', async () => {
        // The root render() would try to read the bundled fonts, which a
        // Worker cannot.
        expect(workerd.render).not.toBe(rootRender)
        const error = await settle(
            workerd.render(document({}, [page({}, [text('Hello')])])),
        )
        expect(error).toBeInstanceOf(TypeError)
        expect(error).toMatchObject({
            message: expect.stringContaining(
                'createEngine({ fonts, defaultFont: false })',
            ),
        })
    })

    test('renderXmlInvoice() needs an engine and renders with the one it gets', async () => {
        expect(workerd.renderXmlInvoice).not.toBe(rootRenderXmlInvoice)
        const xml = fixture('zugferd/factur-x.xml')
        const error = await settle(
            workerd.renderXmlInvoice(xml, { fileName: 'factur-x.xml' }),
        )
        expect(error).toBeInstanceOf(TypeError)
        expect(error).toMatchObject({
            message: expect.stringContaining('needs options.engine'),
        })
        const pdf = await workerd.renderXmlInvoice(xml, {
            fileName: 'factur-x.xml',
            engine: { render: () => Promise.resolve(new Uint8Array([1])) },
        })
        expect([...pdf]).toEqual([1])
    })
})
