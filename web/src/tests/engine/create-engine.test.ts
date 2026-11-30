import { describe, expect, test } from 'bun:test'
import { readFileSync } from 'node:fs'
import {
    createEngine,
    type DocumentInput,
    RentnerPdfError,
} from '../../index.ts'

const fixture = (path: string): Uint8Array =>
    new Uint8Array(
        readFileSync(new URL(`../../../../fixtures/${path}`, import.meta.url)),
    )

const font = new Uint8Array(
    readFileSync(new URL('../../fonts/NotoSans-Regular.ttf', import.meta.url)),
)
const fixtureDocument = (path: string): DocumentInput =>
    JSON.parse(new TextDecoder().decode(fixture(path))) as DocumentInput

const hello: DocumentInput = {
    meta: { title: 'Hello world' },
    pages: [{ children: [{ t: 'text', text: 'Hello, world!' }] }],
}

const header = (pdf: Uint8Array): string =>
    new TextDecoder('latin1').decode(pdf.subarray(0, 5))

describe('createEngine', () => {
    test('renders a document without an explicit IR version', async () => {
        const engine = await createEngine({ fonts: [font] })
        const pdf = await engine.render(hello)
        expect(pdf).toBeInstanceOf(Uint8Array)
        expect(header(pdf)).toBe('%PDF-')
    })

    test('async and sync rendering produce identical bytes', async () => {
        const engine = await createEngine({ fonts: [font] })
        const contract = fixtureDocument('ir/contract.json')
        const asyncPdf = await engine.render(contract)
        expect(Buffer.compare(asyncPdf, engine.renderSync(contract))).toBe(0)
    })

    test('reports invalid documents with code and path', async () => {
        const engine = await createEngine({ fonts: [font] })
        const invalid = { ...hello, v: 1 }
        const error = await engine
            .render(invalid)
            .catch((caught: unknown) => caught)
        expect(error).toBeInstanceOf(RentnerPdfError)
        expect(error).toMatchObject({ code: 'INVALID_DOCUMENT', path: 'v' })
        expect(() => engine.renderSync(invalid)).toThrow(RentnerPdfError)
    })

    test('text needs a font without the default font', async () => {
        const engine = await createEngine({ defaultFont: false })
        expect(() => engine.renderSync(hello)).toThrow(
            expect.objectContaining({
                code: 'FONT_NOT_FOUND',
                path: 'pages[0].children[0]',
            }),
        )
    })

    test('rejects invalid font files when the engine is created', async () => {
        const error = await createEngine({
            fonts: [new TextEncoder().encode('not a font')],
        }).catch((caught: unknown) => caught)
        expect(error).toMatchObject({ code: 'UNSUPPORTED_FONT' })
    })
})
