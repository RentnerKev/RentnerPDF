// PDF/A, attachments, letterheads, custom XMP metadata and the Factur-X
// descriptor through the TypeScript API: the `Document` props, the factory,
// the encoder's asset buffers, errors with code and path, and the React
// path. The Rust tests check the
// PDF objects in detail; veraPDF and Mustang validate the output in CI.
import { describe, expect, test } from 'bun:test'
import { encodeDocument } from '../../engine/encode.ts'
import {
    createEngine,
    Document,
    document,
    Image,
    image,
    Page,
    page,
    RentnerPdfError,
    Text,
    text,
} from '../../index.ts'
import { renderToPdf } from '../../react.ts'
import { fixture, pdfText } from '../fixtures.ts'
import { toReact } from '../react/own-to-react.ts'

const xml = '<?xml version="1.0" encoding="UTF-8"?><invoice/>'
const creationDate = '2026-12-01T09:30:00+01:00'

const invoice = (
    <Document
        title="Invoice"
        creationDate={creationDate}
        standard="pdf-a-3b"
        attachments={[
            {
                name: 'factur-x.xml',
                src: xml,
                mimeType: 'text/xml',
                description: 'Factur-X invoice',
                relationship: 'Alternative',
                modificationDate: new Date(Date.UTC(2026, 10, 30, 18)),
            },
        ]}
        facturX={{ conformanceLevel: 'EN 16931' }}
    >
        <Page className="p-page">
            <Text>Invoice 2026-0042</Text>
        </Page>
    </Document>
)

const archive = [
    {
        namespace: 'https://example.com/ns/archive/1.0/',
        prefix: 'archive',
        properties: [
            {
                name: 'recordId',
                value: 'R-2026-0042',
                description: 'The record in the archive',
            },
            {
                name: 'tags',
                value: ['letter', 'customer'],
                description: 'Search tags',
            },
        ],
    },
] as const

async function failure(promise: Promise<unknown>): Promise<unknown> {
    return promise.then(
        () => {
            throw new Error('the render must fail')
        },
        (error: unknown) => error,
    )
}

describe('standards', () => {
    test('a PDF/A-3b invoice carries its attachment and Factur-X descriptor', async () => {
        const engine = await createEngine()
        const pdf = pdfText(await engine.render(invoice))
        expect(pdf).toContain('<pdfaid:part>3</pdfaid:part>')
        expect(pdf).toContain('<pdfaid:conformance>B</pdfaid:conformance>')
        expect(pdf).toContain('/OutputIntents')
        expect(pdf).toContain('/AFRelationship/Alternative')
        expect(pdf).toContain('/ModDate(D:20261130180000Z')
        expect(pdf).toContain(
            '<fx:ConformanceLevel>EN 16931</fx:ConformanceLevel>',
        )
    })

    test('renders are deterministic and the React path writes the same bytes', async () => {
        const engine = await createEngine()
        const expected = await engine.render(invoice)
        expect(Buffer.compare(await engine.render(invoice), expected)).toBe(0)
        const react = await renderToPdf(toReact(invoice), { engine })
        expect(Buffer.compare(react, expected)).toBe(0)
    })

    test('the factory takes one standard or a list and dates as Date', () => {
        const built = document(
            {
                standard: ['pdf-a-2u'],
                attachments: [
                    {
                        name: 'data.csv',
                        src: 'a;b',
                        modificationDate: new Date(Date.UTC(2026, 10, 30)),
                    },
                ],
                facturX: { conformanceLevel: 'BASIC' },
            },
            [page({}, [text('x')])],
        )
        expect(built).toMatchObject({
            standards: ['pdf-a-2u'],
            attachments: [
                {
                    name: 'data.csv',
                    src: 'a;b',
                    modificationDate: '2026-11-30T00:00:00.000Z',
                },
            ],
            facturX: { conformanceLevel: 'BASIC' },
        })
        expect(document({ standard: 'pdf-a-3u' }).standards).toEqual([
            'pdf-a-3u',
        ])
        // Documents without these props keep their IR as before.
        expect(Object.keys(document({ title: 'x' }))).toEqual([
            'v',
            'meta',
            'pages',
        ])
    })

    test('attachments get buffers of their own', () => {
        const logo = fixture('images/rgb.png')
        const encoded = encodeDocument(
            document(
                {
                    attachments: [
                        { name: 'logo.png', src: logo },
                        { name: 'factur-x.xml', src: xml },
                    ],
                },
                [page({}, [image({ src: logo }), image({ src: logo })])],
            ),
        )
        const ir = JSON.parse(new TextDecoder().decode(encoded.ir)) as {
            pages: { children: { asset: number }[] }[]
            attachments: { asset: number; name: string }[]
        }
        // Both images share one buffer; the attachments have their own.
        expect(ir.pages[0]?.children.map((node) => node.asset)).toEqual([0, 0])
        expect(ir.attachments).toEqual([
            { asset: 1, name: 'logo.png' },
            { asset: 2, name: 'factur-x.xml' },
        ])
        expect(encoded.assets[1]).toBe(logo)
        expect(new TextDecoder().decode(encoded.assets[2])).toBe(xml)
    })

    test('what the standard forbids fails with STANDARD_VIOLATION and a path', async () => {
        const engine = await createEngine()
        const undated = await failure(
            engine.render(
                <Document standard="pdf-a-2b">
                    <Page>
                        <Text>x</Text>
                    </Page>
                </Document>,
            ),
        )
        expect(undated).toBeInstanceOf(RentnerPdfError)
        expect(undated).toMatchObject({
            code: 'STANDARD_VIOLATION',
            path: 'meta.creationDate',
        })
        const translucent = await failure(
            engine.render(
                <Document standard="pdf-a-1b" creationDate={creationDate}>
                    <Page>
                        <Image src={fixture('images/rgba.png')} />
                    </Page>
                </Document>,
            ),
        )
        expect(translucent).toMatchObject({
            code: 'STANDARD_VIOLATION',
            path: 'pages[0].children[0]',
        })
        const combined = await failure(
            engine.render(
                <Document
                    title="Report"
                    lang="en"
                    standard={['pdf-a-4', 'pdf-ua-1']}
                    creationDate={creationDate}
                >
                    <Page />
                </Document>,
            ),
        )
        expect(combined).toMatchObject({
            code: 'INVALID_DOCUMENT',
            path: 'standards[1]',
        })
    })

    test('letterheads are drawn again in PDF/A and PDF/UA', async () => {
        const engine = await createEngine()
        for (const standard of ['pdf-a-3b', 'pdf-a-4f', 'pdf-ua-1'] as const) {
            const pdf = pdfText(
                // eslint-disable-next-line no-await-in-loop -- one standard after another
                await engine.render(
                    <Document
                        title="Letter"
                        lang="en"
                        standard={standard}
                        creationDate={creationDate}
                    >
                        <Page
                            letterhead={{
                                src: fixture('pdf/letterhead-features.pdf'),
                            }}
                        >
                            <Image src={fixture('images/rgb.png')} alt="" />
                        </Page>
                    </Document>,
                ),
            )
            expect(pdf).not.toContain('/FunctionType 4')
            expect(pdf).toContain(
                standard === 'pdf-ua-1' ? '<pdfuaid:part>1' : '<pdfaid:part>',
            )
        }
    })

    test('custom XMP metadata reaches the PDF through JSX, the factory and React', async () => {
        const engine = await createEngine()
        const letter = (
            <Document
                title="Letter"
                creationDate={creationDate}
                standard="pdf-a-2b"
                xmp={archive}
            >
                <Page>
                    <Text>Dear customer</Text>
                </Page>
            </Document>
        )
        const pdf = await engine.render(letter)
        const written = pdfText(pdf)
        expect(written).toContain(
            '<archive:recordId>R-2026-0042</archive:recordId>',
        )
        expect(written).toContain('<pdfaProperty:valueType>seq Text<')
        const react = await renderToPdf(toReact(letter), { engine })
        expect(Buffer.compare(react, pdf)).toBe(0)
        const built = document({ xmp: archive }, [page({}, [text('x')])])
        expect(built.meta?.xmp).toEqual(archive)
        // The factory copies the lists, so the caller's arrays stay apart.
        expect(built.meta?.xmp?.[0]?.properties[1]?.value).not.toBe(
            archive[0].properties[1].value,
        )
        const reserved = await failure(
            engine.render(
                <Document
                    xmp={[
                        {
                            namespace: 'http://purl.org/dc/elements/1.1/',
                            prefix: 'dcx',
                            properties: [{ name: 'title', value: 'x' }],
                        },
                    ]}
                >
                    <Page />
                </Document>,
            ),
        )
        expect(reserved).toMatchObject({
            code: 'INVALID_DOCUMENT',
            path: 'meta.xmp[0].namespace',
        })
    })

    test('invalid attachments fail with INVALID_DOCUMENT and a path', async () => {
        const engine = await createEngine()
        const source = await failure(
            engine.render({
                pages: [],
                attachments: [{ name: 'a.xml', src: 42 as never }],
            }),
        )
        expect(source).toMatchObject({
            code: 'INVALID_DOCUMENT',
            path: 'attachments[0].src',
        })
        const factur = await failure(
            engine.render(
                <Document
                    standard="pdf-a-3b"
                    creationDate={creationDate}
                    facturX={{ conformanceLevel: 'EN 16931' }}
                >
                    <Page />
                </Document>,
            ),
        )
        expect(factur).toMatchObject({
            code: 'INVALID_DOCUMENT',
            path: 'facturX.documentFileName',
        })
    })
})
