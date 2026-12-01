import { describe, expect, test } from 'bun:test'
import { readFileSync } from 'node:fs'
import {
    createEngine,
    Document,
    document,
    Image,
    image,
    Keep,
    Page,
    page,
    PageBreak,
    RentnerPdfError,
    Text,
} from '../../index.ts'
import { fixture, notoSans, pageCount, pdfText } from '../fixtures.ts'

const png = fixture('images/rgb.png')
const jpeg = fixture('images/photo.jpg')

const lineOf = (marker: string): number =>
    readFileSync(import.meta.path, 'utf8')
        .split(/\r?\n/)
        .findIndex((line) => line.includes(marker)) + 1

describe('images', () => {
    test('render from bytes through JSX and factories alike', async () => {
        const engine = await createEngine({ fonts: [notoSans] })
        const fromJsx = await engine.render(
            <Document>
                <Page>
                    <Image src={png} alt="Logo" className="w-32" />
                    <Image src={jpeg.buffer as ArrayBuffer} />
                </Page>
            </Document>,
        )
        const factories = document({}, [
            page({}, [
                image({ src: png, alt: 'Logo', className: 'w-32' }),
                image({ src: jpeg }),
            ]),
        ])
        expect(Buffer.compare(fromJsx, await engine.render(factories))).toBe(0)
        expect(Buffer.compare(fromJsx, engine.renderSync(factories))).toBe(0)
        const text = pdfText(fromJsx)
        expect(text).toContain('/Subtype/Image')
        expect(text).toContain('/DCTDecode')
    })

    test('an image used twice is sent and embedded once', async () => {
        const engine = await createEngine({ fonts: [notoSans] })
        const pdf = await engine.render(
            document({}, [
                page({}, [image({ src: png }), image({ src: png })]),
            ]),
        )
        expect(pdfText(pdf).match(/\/Subtype\/Image/g)).toHaveLength(1)
    })

    test('the image cache keeps renders identical and can be turned off', async () => {
        const doc = document({}, [
            page({}, [
                image({ src: png }),
                image({ src: fixture('images/rgba.png') }),
                image({ src: jpeg }),
            ]),
        ])
        const cached = await createEngine({ fonts: [notoSans] })
        const first = await cached.render(doc)
        const engines = await Promise.all([
            createEngine({ fonts: [notoSans], cache: { imageBytesMax: 0 } }),
            createEngine({
                fonts: [notoSans],
                backend: 'wasm',
                cache: { imageBytesMax: 1024 },
            }),
        ])
        for (const pdf of [
            await cached.render(doc),
            ...(await Promise.all(engines.map((engine) => engine.render(doc)))),
        ]) {
            expect(Buffer.compare(pdf, first)).toBe(0)
        }
        for (const imageBytesMax of [-1, 1.5, 2 ** 32]) {
            expect(createEngine({ cache: { imageBytesMax } })).rejects.toThrow(
                RangeError,
            )
        }
    })

    test('PageBreak starts a new page and Keep moves a group whole', async () => {
        const engine = await createEngine({ fonts: [notoSans] })
        const lines = Array.from({ length: 40 }, (_, index) => `Line ${index}`)
        const detailed = await engine.renderDetailed(
            <Document>
                <Page size="A5">
                    <Text>First</Text>
                    <PageBreak />
                    <Text>Second</Text>
                    <Keep>
                        <Text>{lines.join('\n')}</Text>
                    </Keep>
                    <PageBreak />
                </Page>
            </Document>,
        )
        // Page 1: First. Page 2: Second; the 40 lines (60 pt short of a
        // page) do not fit below it and move whole to page 3. The trailing
        // break adds no page.
        expect(detailed.pageCount).toBe(3)
        expect(pageCount(detailed.pdf)).toBe(3)
        expect(detailed.warnings).toEqual([])
    })

    test('unsupported images fail with the code, path and JSX source', async () => {
        const engine = await createEngine({ fonts: [notoSans] })
        const bad = new TextEncoder().encode('GIF? no')
        const error = await engine
            .render(
                <Document>
                    <Page>
                        <Text>Logo</Text>
                        <Image src={bad} /> {/* marker: bad image */}
                    </Page>
                </Document>,
            )
            .catch((caught: unknown) => caught)
        expect(error).toBeInstanceOf(RentnerPdfError)
        expect(error).toMatchObject({
            code: 'UNSUPPORTED_IMAGE',
            path: 'pages[0].children[1]',
        })
        expect(error).toHaveProperty(
            'source.lineNumber',
            lineOf('marker: bad image'),
        )
    })

    test('a path or URL is not an image source', async () => {
        const engine = await createEngine({ fonts: [notoSans] })
        const error = await engine
            .render({
                pages: [
                    {
                        children: [
                            {
                                t: 'image',
                                src: 'logo.png' as unknown as Uint8Array,
                            },
                        ],
                    },
                ],
            })
            .catch((caught: unknown) => caught)
        expect(error).toMatchObject({
            code: 'INVALID_DOCUMENT',
            path: 'pages[0].children[0].src',
        })
    })
})
