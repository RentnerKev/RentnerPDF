import { describe, expect, test } from 'bun:test'
import { deflateRawSync, deflateSync } from 'node:zlib'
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

function documentWithLetterheadContent(
    content: Buffer,
    filter = '',
): DocumentInput {
    const objects = [
        Buffer.from('<< /Type /Catalog /Pages 2 0 R >>'),
        Buffer.from('<< /Type /Pages /Kids [3 0 R] /Count 1 >>'),
        Buffer.from(
            '<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Contents 4 0 R >>',
        ),
        Buffer.concat([
            Buffer.from(`<< /Length ${content.length} ${filter} >>\nstream\n`),
            content,
            Buffer.from('\nendstream'),
        ]),
    ]
    const header = Buffer.from('%PDF-1.7\n')
    const parts = [header]
    let length = header.length
    const entries = objects
        .map((object, index) => {
            const offset = length
            const part = Buffer.concat([
                Buffer.from(`${index + 1} 0 obj\n`),
                object,
                Buffer.from('\nendobj\n'),
            ])
            parts.push(part)
            length += part.length
            return `${String(offset).padStart(10, '0')} 00000 n \n`
        })
        .join('')
    const size = objects.length + 1
    parts.push(
        Buffer.from(
            `xref\n0 ${size}\n0000000000 65535 f \n${entries}` +
                `trailer\n<< /Size ${size} /Root 1 0 R >>\nstartxref\n${length}\n%%EOF\n`,
        ),
    )
    return document({}, [page({ letterhead: { src: Buffer.concat(parts) } })])
}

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

    test('raw and ASCIIHex-wrapped zlib content embeds identically on both backends', async () => {
        using native = await createEngine({ backend: 'native' })
        using wasm = await createEngine({ backend: 'wasm' })
        const content = Buffer.from('0 0 1 rg 10 10 50 50 re f')
        const reference = await native.render(
            documentWithLetterheadContent(content),
        )
        expect(pdfText(reference)).toContain('/Subtype/Form')

        const raw = documentWithLetterheadContent(
            deflateRawSync(content),
            '/Filter /FlateDecode',
        )
        const chained = documentWithLetterheadContent(
            Buffer.from(`${deflateSync(content).toString('hex')}>`),
            '/Filter [/ASCIIHexDecode /FlateDecode]',
        )
        const results = await Promise.all([
            native.render(raw),
            wasm.render(raw),
            native.render(chained),
            wasm.render(chained),
        ])
        for (const pdf of results) {
            expect(Buffer.compare(pdf, reference)).toBe(0)
        }
    })

    test.each(['native', 'wasm'] as const)(
        '%s applies the letterhead budget to decoded page content',
        async (backend) => {
            const budget = 24 * 1024
            using engine = await createEngine({
                backend,
                limits: { maxLetterheadParseBytes: budget },
            })
            const small = deflateRawSync(Buffer.from('10 10 5 5 re f'))
            const commands = Array.from(
                { length: 2200 },
                (_, index) =>
                    `${index % 160} ${Math.floor(index / 160)} 1 1 re f\n`,
            ).join('')
            const large = deflateRawSync(Buffer.from(commands))
            expect(large.length).toBeLessThan(budget)
            expect(commands.length).toBeGreaterThan(budget)
            expect(
                pdfText(
                    await engine.render(
                        documentWithLetterheadContent(
                            small,
                            '/Filter /FlateDecode',
                        ),
                    ),
                ),
            ).toContain('/Subtype/Form')
            await expect(
                engine.render(
                    documentWithLetterheadContent(
                        large,
                        '/Filter /FlateDecode',
                    ),
                ),
            ).rejects.toMatchObject({
                code: 'LIMIT_EXCEEDED',
                path: 'pages[0].letterhead',
            })
        },
    )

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
