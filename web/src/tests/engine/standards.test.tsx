// PDF/A, attachments and the Factur-X descriptor through the TypeScript
// API: the `Document` props, the factory, the encoder's asset buffers,
// errors with code and path, and the React path. The Rust tests check the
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

const failure = async (promise: Promise<unknown>): Promise<unknown> =>
    promise.then(
        () => {
            throw new Error('the render must fail')
        },
        (error: unknown) => error,
    )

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
        const letterhead = await failure(
            engine.render(
                <Document standard="pdf-a-3b" creationDate={creationDate}>
                    <Page letterhead={{ src: fixture('pdf/letterhead.pdf') }}>
                        <Image src={fixture('images/rgb.png')} />
                    </Page>
                </Document>,
            ),
        )
        expect(letterhead).toMatchObject({
            code: 'STANDARD_VIOLATION',
            path: 'pages[0].letterhead',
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
