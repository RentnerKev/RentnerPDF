import { describe, expect, test } from 'bun:test'
import { encodeDocument } from '../../engine/encode.ts'
import {
    createEngine,
    type DocumentInput,
    Document,
    document,
    Page,
    page,
    Text,
    text,
} from '../../index.ts'
import { fixture, notoSans, pageCount, pdfText } from '../fixtures.ts'

const letterhead = fixture('pdf/letterhead.pdf')

describe('letterheads', () => {
    test('a PDF page is drawn behind every page of its template', async () => {
        const engine = await createEngine({ fonts: [notoSans] })
        const lines = Array.from({ length: 80 }, (_, index) => `Line ${index}`)
        const pdf = await engine.render(
            <Document>
                <Page className="p-[25mm]" letterhead={{ src: letterhead }}>
                    <Text>{lines.join('\n')}</Text>
                </Page>
            </Document>,
        )
        expect(pageCount(pdf)).toBe(3)
        expect(pdfText(pdf)).toContain('/Subtype/Form')
        const factories = await engine.render(
            document({}, [
                page(
                    { className: 'p-[25mm]', letterhead: { src: letterhead } },
                    [text(lines.join('\n'))],
                ),
            ]),
        )
        expect(Buffer.compare(pdf, factories)).toBe(0)
    })

    test('the PDF travels once in the asset channel', () => {
        const { ir, assets } = encodeDocument(
            document({}, [
                page({ letterhead: { src: letterhead, page: 0 } }),
                page({ letterhead: { src: letterhead } }),
            ]),
        )
        expect(JSON.parse(new TextDecoder().decode(ir))).toMatchObject({
            pages: [
                { letterhead: { asset: 0, page: 0 } },
                { letterhead: { asset: 0 } },
            ],
        })
        expect(assets).toEqual([letterhead])
    })

    test('errors point at the letterhead', async () => {
        const engine = await createEngine({ fonts: [notoSans] })
        const bad = {
            pages: [{ letterhead: { src: 'letterhead.pdf' } }],
        } as unknown as DocumentInput
        const errors = await Promise.all(
            [
                bad,
                document({}, [
                    page({ letterhead: { src: letterhead, page: 3 } }),
                ]),
            ].map((input) =>
                engine.render(input).catch((caught: unknown) => caught),
            ),
        )
        expect(errors[0]).toMatchObject({
            code: 'INVALID_DOCUMENT',
            path: 'pages[0].letterhead.src',
        })
        expect(errors[1]).toMatchObject({
            code: 'INVALID_DOCUMENT',
            path: 'pages[0].letterhead.page',
        })
    })
})
