// How a PDF reader opens the document: the same in both JSX paths and in
// every engine, and what merged and exported files keep of it.
import { afterAll, beforeAll, describe, expect, test } from 'bun:test'
import {
    createEngine,
    document,
    Document,
    type DocumentAttributes,
    type Engine,
    Page,
    renderToIrSync,
    Text,
} from '../../index.ts'
import * as React from '../../react.ts'
import { pdfText } from '../fixtures.ts'
import { toReact } from '../react/own-to-react.ts'
import { same } from '../same-bytes.ts'

type View = DocumentAttributes['initialView']

const full = {
    page: 2,
    zoom: 'page-width',
    layout: 'spread',
    sidebar: 'outline',
} as const satisfies View

function manual(initialView?: View, attributes: DocumentAttributes = {}) {
    return (
        <Document {...attributes} {...(initialView && { initialView })}>
            <Page size={{ width: 300, height: 200 }}>
                <Text role="h1">One</Text>
            </Page>
            <Page size={{ width: 300, height: 200 }}>
                <Text>Two</Text>
            </Page>
        </Document>
    )
}

describe.each(['native', 'wasm'] as const)('%s', (backend) => {
    let engine: Engine
    beforeAll(async () => {
        engine = await createEngine({ backend })
    })
    afterAll(() => engine.close())

    test('writes the view into the catalog', () => {
        const text = pdfText(engine.renderSync(manual(full)))
        expect(text.includes('/PageLayout/TwoColumnLeft')).toBe(true)
        expect(text.includes('/PageMode/UseOutlines')).toBe(true)
        expect(text.includes('/FitH null]')).toBe(true)
    })

    test('a page that the document does not have fails', () => {
        expect(() => engine.renderSync(manual({ page: 3 }))).toThrow(
            'it has 2 pages',
        )
    })

    test('merged and exported files keep the arrangement', async () => {
        const pdf = engine.renderSync(manual({ ...full, print: true }))
        expect(pdfText(pdf).includes('/N/Print')).toBe(true)
        const plain = engine.renderSync(manual())
        for (const kept of [
            await engine.exportPages(pdf, { pages: [0] }),
            await engine.mergePdfs([pdf, plain]),
        ]) {
            const text = pdfText(kept)
            expect(text.includes('TwoColumnLeft')).toBe(true)
            expect(text.includes('UseOutlines')).toBe(true)
            // The page can be gone, and nobody asked to print the new file.
            expect(text.includes('OpenAction')).toBe(false)
        }
        const last = pdfText(await engine.mergePdfs([plain, pdf]))
        expect(last.includes('TwoColumnLeft')).toBe(false)
    })
})

test('both JSX paths write the same document', async () => {
    const attributes = {
        creationDate: '2026-12-01',
        modificationDate: new Date(Date.UTC(2026, 11, 5, 10)),
    }
    const ir = renderToIrSync(manual(full, attributes))
    expect(ir.initialView).toEqual(full)
    expect(ir.meta).toEqual({
        creationDate: '2026-12-01',
        modificationDate: '2026-12-05T10:00:00.000Z',
    })
    const engine = await createEngine({ backend: 'native' })
    const own = engine.renderSync(manual(full, attributes))
    const react = await React.renderToPdf(toReact(manual(full, attributes)), {
        engine,
    })
    expect(same(own, react)).toBe(true)
    expect(pdfText(own).includes('/ModDate(D:20261205100000Z)')).toBe(true)
    await engine.close()
})

test('the print dialog is not possible in an archive', async () => {
    const engine = await createEngine({ backend: 'native' })
    const archive = manual(
        { print: true },
        { standard: 'pdf-a-3b', creationDate: '2026-12-01' },
    )
    expect(() => engine.renderSync(archive)).toThrow('print dialog')
    await engine.close()
})

test('a value that is no object fails instead of doing nothing', () => {
    for (const value of [true, 'print', 2, ['outline']]) {
        const view = value as unknown as View
        const message = `initialView must be an object, such as { zoom: 'page-width', sidebar: 'outline' }; got ${JSON.stringify(value)}`
        expect(() => renderToIrSync(manual(view))).toThrow(message)
        expect(() => document({ initialView: view }, [])).toThrow(message)
    }
})
