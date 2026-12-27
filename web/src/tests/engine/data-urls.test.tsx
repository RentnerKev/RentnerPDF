// `data:` URLs as sources: what `import photo from './photo.jpg?inline'`
// gives. The PDFs are the same as with the bytes, and nothing is loaded.
import { afterAll, beforeAll, describe, expect, test } from 'bun:test'
import {
    createEngine,
    Document,
    document,
    type Engine,
    image,
    Image,
    type ImageSource,
    Page,
    page,
    type PdfElement,
    RentnerPdfError,
    svg,
    Svg,
    type SvgSource,
    Text,
    View,
} from '../../index.ts'
import { dataUrlBytes } from '../../engine/data-url.ts'
import { encodeDocument } from '../../engine/encode.ts'
import type { DocumentInput } from '../../ir/Types/input.types.ts'
import { renderToPdf } from '../../react.ts'
import { fixture, notoSans, pdfText } from '../fixtures.ts'
import { toReact } from '../react/own-to-react.ts'
import { same } from '../same-bytes.ts'

const photo = fixture('images/photo.jpg')
const markup =
    '<svg xmlns="http://www.w3.org/2000/svg" width="100%" viewBox="0 0 40 40"><title>Größe 5 €</title><circle cx="20" cy="20" r="18" fill="#0f766e"/></svg>'

function dataUrl(bytes: Uint8Array | string, type = 'image/png'): string {
    return `data:${type};base64,${Buffer.from(bytes).toString('base64')}`
}

const engines: { native?: Engine; wasm?: Engine } = {}
beforeAll(async () => {
    engines.native = await createEngine({ backend: 'native' })
    engines.wasm = await createEngine({ backend: 'wasm' })
})
afterAll(async () => {
    await Promise.all([engines.native?.close(), engines.wasm?.close()])
})

function engine(name: 'native' | 'wasm'): Engine {
    const created = engines[name]
    if (created === undefined) throw new Error(`no ${name} engine`)
    return created
}

function pictures(source: ImageSource, drawing: SvgSource): PdfElement {
    return (
        <Document>
            <Page size="A6" className="p-4">
                <Image src={source} alt="Green hills" className="w-32" />
                <Svg src={drawing} alt="Logo" className="size-10" />
            </Page>
        </Document>
    )
}

function nodes(source: ImageSource, drawing: SvgSource): DocumentInput {
    return document({}, [
        page({ size: 'A6', className: 'p-4' }, [
            image({ src: source, alt: 'Green hills', className: 'w-32' }),
            svg({ src: drawing, alt: 'Logo', className: 'size-10' }),
        ]),
    ])
}

describe('images and SVGs', () => {
    const urls = [
        ['base64', dataUrl(markup, 'image/svg+xml')],
        ['percent-encoded', `data:image/svg+xml,${encodeURIComponent(markup)}`],
        // Vite encodes only what a URL cannot have.
        [
            'partly percent-encoded',
            `data:image/svg+xml;charset=utf-8,${markup.replaceAll('<', '%3c').replaceAll('#', '%23')}`,
        ],
    ] as const

    for (const [name, drawing] of urls) {
        test(`give the PDF of their bytes, with a ${name} SVG`, async () => {
            const source = dataUrl(photo, 'image/jpeg')
            const expected = await engine('native').render(
                pictures(photo, markup),
            )
            expect(pdfText(expected)).toContain('/DCTDecode')
            const pdfs = await Promise.all([
                engine('native').render(pictures(source, drawing)),
                engine('native').render(nodes(source, drawing)),
                engine('wasm').render(pictures(source, drawing)),
                ...(['native', 'wasm'] as const).map((backend) =>
                    renderToPdf(toReact(pictures(source, drawing)), {
                        engine: engine(backend),
                    }),
                ),
            ])
            expect(pdfs.map((pdf) => same(pdf, expected))).toEqual(
                pdfs.map(() => true),
            )
        })
    }

    for (const file of [
        'rgb.png',
        'photo.jpg',
        'frames.gif',
        'animated.webp',
    ]) {
        test(`the content decides the format of ${file}, not the type`, async () => {
            const bytes = fixture(`images/${file}`)
            const [fromUrl, fromBytes] = await Promise.all(
                [dataUrl(bytes, 'application/octet-stream'), bytes].map(
                    (source) =>
                        engine('native').render(pictures(source, markup)),
                ),
            )
            expect(same(fromUrl!, fromBytes!)).toBe(true)
        })
    }

    test('the same picture is decoded and embedded once', async () => {
        // Two strings with the same content, not one object.
        const [first, second] = [dataUrl(photo), dataUrl(photo)]
        const input = document({}, [
            page({}, [
                image({ src: first }),
                image({ src: second }),
                svg({ src: `data:,${markup}` }),
                svg({ src: `data:,${markup}` }),
            ]),
        ])
        const transfer: ArrayBuffer[] = []
        const { assets, ir } = encodeDocument(input, transfer)
        expect(assets.map((bytes) => Buffer.from(bytes))).toEqual([
            Buffer.from(photo),
            Buffer.from(markup),
        ])
        // The encoder made the bytes, so a worker gets them without a copy.
        expect(transfer).toEqual([
            assets[0]!.buffer as ArrayBuffer,
            assets[1]!.buffer as ArrayBuffer,
            ir.buffer as ArrayBuffer,
        ])
        const pdf = await renderToPdf(
            toReact(
                <Document>
                    <Page>
                        <Image src={first} alt="" />
                        <Image src={second} alt="" />
                    </Page>
                </Document>,
            ),
        )
        expect(pdfText(pdf).match(/\/Subtype\/Image/g)).toHaveLength(1)
    })
})

/** Both runtimes fail with the same code and message. */
async function failure(node: PdfElement): Promise<string> {
    const doc = (
        <Document>
            <Page>
                <View>{node}</View>
            </Page>
        </Document>
    )
    const errors = await Promise.all(
        [
            engine('native').render(doc),
            renderToPdf(toReact(doc), { engine: engine('native') }),
        ].map((render) => render.catch((error: unknown) => error)),
    )
    const [own, react] = errors.map((error) => {
        if (!(error instanceof RentnerPdfError)) throw new Error('no error')
        expect(error.code).toBe('INVALID_DOCUMENT')
        return error.message
    })
    // Only the own runtime knows the path of the node.
    expect(own).toStartWith(react!)
    return react!
}

describe('what is no source', () => {
    for (const source of [
        '',
        './photo.jpg',
        '/assets/logo.svg',
        'C:\\photos\\hills.png',
        'http://localhost/photo.jpg',
        'https://example.com/logo.svg',
        'file:///photo.jpg',
        'blob:http://localhost/0f766e',
    ]) {
        test(`"${source}" fails before rendering`, async () => {
            expect(await failure(<Image src={source} />)).toBe(
                'image src must be the image bytes (Uint8Array or ArrayBuffer) or a data URL with them; read files or fetch URLs before rendering',
            )
            expect(await failure(<Svg src={source} />)).toBe(
                'svg src must be SVG markup, the bytes of an SVG file (Uint8Array or ArrayBuffer) or a data URL with them; read files or fetch URLs before rendering',
            )
        })
    }

    const content = 'iVBORw0KGgo'.repeat(10_000)
    for (const [problem, source] of [
        ['a missing comma', `data:image/png;base64${content}`],
        ['a wrong character', `data:image/png;base64,${content}*`],
        ['bytes as text', `data:image/png,%ff%d8${content}`],
    ] as const) {
        test(`${problem} fails without repeating the data URL`, async () => {
            expect(await failure(<Image src={source} />)).toBe(
                'image src is a broken data URL; it must look like "data:image/png;base64,…", with valid content',
            )
            expect(await failure(<Svg src={source} />)).toBe(
                'svg src is a broken data URL; it must look like "data:image/svg+xml;base64,…" or "data:image/svg+xml,%3Csvg…", with valid content',
            )
        })
    }

    test('markup is no image, also after an SVG with the same text', async () => {
        expect(
            await failure(
                <>
                    <Svg src={markup} />
                    <Image src={markup} />
                </>,
            ),
        ).toStartWith('image src must be the image bytes')
    })

    test('a data URL with something else fails like its bytes', async () => {
        const [fromUrl, fromBytes] = await Promise.all(
            [dataUrl('GIF? no'), Buffer.from('GIF? no')].map((source) =>
                engine('native')
                    .render(pictures(source, markup))
                    .catch((error: unknown) => error),
            ),
        )
        expect(fromUrl).toMatchObject({ code: 'UNSUPPORTED_IMAGE' })
        expect(fromUrl).toEqual(fromBytes)
    })

    test('the size limit counts the bytes of the file', async () => {
        const input = document({}, [page({}, [image({ src: dataUrl(photo) })])])
        const [fits, tooSmall] = await Promise.all(
            [photo.length, photo.length - 1].map((maxAssetBytes) =>
                createEngine({ limits: { maxAssetBytes } }),
            ),
        )
        await fits!.render(input)
        await expect(tooSmall!.render(input)).rejects.toMatchObject({
            code: 'LIMIT_EXCEEDED',
        })
        await Promise.all([fits!.close(), tooSmall!.close()])
    })

    test('attachments keep a text that looks like a data URL', () => {
        const text = 'data:text/plain;base64,YQ=='
        const { assets } = encodeDocument({
            pages: [],
            attachments: [{ name: 'note.txt', src: text }],
        })
        expect(Buffer.from(assets[0]!).toString()).toBe(text)
    })
})

describe('fonts', () => {
    const regular = fixture('fonts/OpenSans-Variable-Subset.ttf')
    const sample = (
        <Document>
            <Page>
                <Text>Hello</Text>
                <Text className="font-[Open_Sans]">Hello</Text>
            </Page>
        </Document>
    )

    test('give the PDF of their bytes, at the start and later', async () => {
        const pdfs = await Promise.all(
            [regular, dataUrl(regular, 'font/ttf')].flatMap((font) => [
                createEngine({ fonts: [notoSans, font] }).then(
                    async (created) => {
                        const pdf = await created.render(sample)
                        await created.close()
                        return pdf
                    },
                ),
                createEngine({ fonts: [notoSans] }).then(async (created) => {
                    await created.registerFont(font)
                    const pdf = await created.render(sample)
                    await created.close()
                    return pdf
                }),
            ]),
        )
        expect(pdfText(pdfs[0]!)).toContain('OpenSans')
        expect(pdfs.map((pdf) => same(pdf, pdfs[0]!))).toEqual(
            pdfs.map(() => true),
        )
    })

    test('the size limit counts the bytes of the file', async () => {
        const options = {
            fonts: [dataUrl(regular, 'font/ttf')],
            defaultFont: false,
        } as const
        const created = await createEngine({
            ...options,
            limits: { maxFontBytes: regular.length },
        })
        await created.close()
        await expect(
            createEngine({
                ...options,
                limits: { maxFontBytes: regular.length - 1 },
            }),
        ).rejects.toMatchObject({ code: 'LIMIT_EXCEEDED' })
    })

    test('paths and broken data URLs fail with a clear message', async () => {
        await expect(
            createEngine({ fonts: [notoSans, './Brand.ttf'] }),
        ).rejects.toThrow(
            new TypeError(
                'fonts[1] must be the bytes of a TrueType, OpenType, WOFF2 or WOFF font (Uint8Array or ArrayBuffer) or a data URL with them; read the file first',
            ),
        )
        await expect(
            engine('native').registerFont('data:font/ttf;base64,ab*d'),
        ).rejects.toThrow(
            new TypeError(
                'font is a broken data URL; it must look like "data:font/woff2;base64,…", with valid content',
            ),
        )
    })
})

function contentOf(url: string): string | undefined {
    const bytes = dataUrlBytes(url)
    return bytes && Buffer.from(bytes).toString()
}

describe('the content of a data URL', () => {
    test('is read as browsers do', () => {
        expect(contentOf('data:,a%20b')).toBe('a b')
        expect(contentOf('data:,100% %C3%A4 ä %e2%82%ac')).toBe('100% ä ä €')
        expect(contentOf('DATA:text/plain;charset=utf-8;BASE64,w6Q=')).toBe('ä')
        // Without padding, with encoded padding and with line breaks.
        expect(contentOf('data:;base64,w6Q')).toBe('ä')
        expect(contentOf('data:;base64,w6Q%3D')).toBe('ä')
        expect(contentOf('data:;base64,\nw6\n Q=\n')).toBe('ä')
        // A fragment is no part of the file, but a color in an SVG is.
        expect(contentOf('data:;base64,w6Q=#logo')).toBe('ä')
        expect(contentOf('data:,<svg fill="#0f766e"/>')).toBe(
            '<svg fill="#0f766e"/>',
        )
        // Only the last parameter is the encoding.
        expect(contentOf('data:text/plain;base64;charset=utf-8,w6Q=')).toBe(
            'w6Q=',
        )
        expect(contentOf('data:,')).toBe('')
    })

    test('is missing in a broken one', () => {
        for (const url of [
            'data:',
            'data:image/png;base64',
            'data:;base64,a',
            'data:;base64,ab*d',
            'data:;base64,w6Q==',
            'data:,%ff',
        ])
            expect([url, contentOf(url)]).toEqual([url, undefined])
    })
})
