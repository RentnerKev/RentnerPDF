// The WebAssembly backend renders the same documents as the native one,
// through the IR and through the React path's markup.
import { describe, expect, test } from 'bun:test'
import { createElement as createReactElement } from 'react'
import {
    createEngine,
    Document,
    document as makeDocument,
    type DocumentInput,
    type Engine,
    Image,
    Keep,
    Page,
    page,
    PageBreak,
    PageReference,
    pageReference,
    RentnerPdfError,
    renderToIrSync,
    Svg,
    Text,
    text,
    TocEntry,
    tocEntry,
    View,
    view,
} from '../../index.ts'
import { toRentnerPdfError } from '../../engine/errors.ts'
import { internalsOf } from '../../engine/markup.ts'
import { renderToPdf } from '../../react.ts'
import { corpusDocuments } from '../corpus/documents.tsx'
import { corpusFonts, corpusTheme } from '../corpus/theme.ts'
import {
    fixture,
    fixtureDocument,
    notoSans,
    pageCount,
    pdfText,
} from '../fixtures.ts'
import { toReact } from '../react/own-to-react.ts'
import { Invoice as ReactInvoice } from '../react/scenarios/invoice.react.tsx'
import { eInvoiceSamples } from '../standards/e-invoices.tsx'

async function engines(
    options: Parameters<typeof createEngine>[0] = {},
): Promise<[Engine, Engine]> {
    return Promise.all([
        createEngine({ ...options, backend: 'native' }),
        createEngine({ ...options, backend: 'wasm' }),
    ])
}

/** The messages of both backends for a document over small byte limits. */
async function limitFailures(document: DocumentInput): Promise<string[]> {
    const both = await engines({
        limits: { maxInputBytes: 200, maxAssetBytes: 16 },
    })
    const results = await Promise.all(
        both.map((engine) =>
            engine.render(document).catch((caught: unknown) => caught),
        ),
    )
    return results.map((error) => {
        expect(error).toBeInstanceOf(RentnerPdfError)
        return error instanceof RentnerPdfError ? error.message : ''
    })
}

const invoice = (
    <Document title="Invoice" lang="de-DE">
        <Page size="A5" className="p-page">
            <View className="flex items-start justify-between">
                <Image src={fixture('images/rgb.png')} className="w-24" />
                <Text className="text-right text-sm">
                    Straße 1{'\n'}12345 Ort
                </Text>
            </View>
            <Keep withNext>
                <Text className="mt-8 text-2xl font-bold">Rechnung</Text>
            </Keep>
            <Text>{'Position\n'.repeat(60)}</Text>
            <PageBreak />
            <Image
                src={fixture('images/photo.jpg')}
                className="h-40 w-full object-cover"
            />
            <Image src={fixture('images/rgba.png')} />
            <Image src={fixture('images/frames.gif')} />
            <Image src={fixture('images/lossless.webp')} />
        </Page>
    </Document>
)

// PDF/A-3b with an attachment and the Factur-X descriptor (Phase 5).
const archivedInvoice = (
    <Document
        title="Invoice"
        lang="de-DE"
        creationDate="2026-12-01T09:30:00+01:00"
        standard="pdf-a-3b"
        attachments={[
            {
                name: 'factur-x.xml',
                src: fixture('zugferd/factur-x.xml'),
                mimeType: 'text/xml',
                description: 'Factur-X invoice',
                relationship: 'Alternative',
            },
        ]}
        facturX={{ conformanceLevel: 'EN 16931' }}
    >
        <Page className="p-page">
            <Image src={fixture('images/rgba.png')} />
            <Text className="text-xl font-bold">Rechnung</Text>
        </Page>
    </Document>
)

// A letter on stationery, with or without a standard.
function letter(standard?: 'pdf-a-3b' | 'pdf-ua-1') {
    return (
        <Document
            title="Letter"
            lang="de-DE"
            creationDate="2026-12-01T09:30:00+01:00"
            standard={standard}
        >
            <Page letterhead={{ src: fixture('pdf/letterhead.pdf') }}>
                <Text>Sehr geehrte Damen und Herren</Text>
            </Page>
        </Document>
    )
}

const documents: [string, () => DocumentInput | typeof invoice][] = [
    ['hello fixture', () => fixtureDocument('hello')],
    ['contract fixture with images', () => fixtureDocument('contract')],
    ['JSX invoice with every image format', () => invoice],
    ['PDF/A-3b invoice with an attachment', () => archivedInvoice],
    [
        'PDF/UA-1 fixture with converging page references',
        () => fixtureDocument('final-layout', 'accessibility'),
    ],
    [
        'PDF/UA-1 fixture with extended structure',
        () => fixtureDocument('structure', 'accessibility'),
    ],
    ...eInvoiceSamples().map(
        ({ name, document }): [string, () => typeof invoice] => [
            `generated e-invoice ${name}`,
            () => document,
        ],
    ),
    // The output corpus (web/src/tests/corpus): native and WebAssembly bytes
    // must match for every document the Rust suites check.
    ...corpusDocuments.map(
        ({ name, element }): [string, () => typeof invoice] => [
            `corpus document ${name}`,
            () => element,
        ],
    ),
]

const svgGlyphFonts = [notoSans, fixture('fonts/NotoEmoji-SVG-Subset.ttf')]

const typographyFixtures = [
    {
        name: 'bidi-bands',
        fonts: corpusFonts,
        pages: 2,
    },
    {
        name: 'cjk-variants',
        fonts: [
            fixture('fonts/NotoSansCJKsc-Subset.otf'),
            fixture('fonts/NotoSansCJKjp-Subset.otf'),
        ],
        pages: 1,
    },
    {
        name: 'emoji-color-fallback',
        fonts: [...svgGlyphFonts, fixture('fonts/NotoEmoji-sbix-Subset.ttf')],
        pages: 1,
    },
]

function staticFallback(className?: string) {
    return (
        <Document>
            <Page>
                <Text className={className}>שלום</Text>
            </Page>
        </Document>
    )
}

function verticalSvg(writingMode: string) {
    return (
        <Document>
            <Page>
                <Svg
                    src={`<svg xmlns="http://www.w3.org/2000/svg" width="80" height="80"><text x="8" y="20" writing-mode="${writingMode}">Vertical</text></svg>`}
                />
            </Page>
        </Document>
    )
}

describe('WebAssembly backend', () => {
    test('interactive form fields render identically through factories, JSX and React', async () => {
        const [native, wasm] = await engines()
        const rect = { x: 16, y: 22, width: 96, height: 18 }
        const formFields = [
            {
                type: 'text',
                page: 1,
                name: 'name',
                label: 'Your name',
                rect,
                value: 'Ada',
            },
            {
                type: 'checkbox',
                page: 1,
                name: 'agree',
                label: 'I agree',
                rect: { ...rect, y: 50 },
                checked: true,
            },
        ] as const
        const element = (
            <Document formFields={formFields}>
                <Page />
            </Document>
        )
        const input = makeDocument({ formFields }, [page({})])
        expect(renderToIrSync(element)).toEqual(input)
        const expected = await native.render(input)
        try {
            const results = await Promise.all([
                native.render(element),
                wasm.render(element),
                renderToPdf(toReact(element), { engine: native }),
                renderToPdf(toReact(element), { engine: wasm }),
            ])
            for (const result of results)
                expect(Buffer.compare(expected, result)).toBe(0)
        } finally {
            await Promise.all([native.close(), wasm.close()])
        }
    })
    for (const { name, fonts, pages } of typographyFixtures) {
        test(`renders typography fixture ${name} like the native backend`, async () => {
            const [native, wasm] = await engines({ fonts })
            const document = fixtureDocument(name, 'text')
            const expected = await native.renderDetailed(document)
            const actual = await wasm.renderDetailed(document)
            expect(expected.warnings).toEqual([])
            expect(actual.warnings).toEqual([])
            expect(expected.pageCount).toBe(pages)
            expect(actual.pageCount).toBe(pages)
            expect(Buffer.compare(actual.pdf, expected.pdf)).toBe(0)
        })
    }

    test('embeds lossy, lossless and animated WebP identically on both backends', async () => {
        const [native, wasm] = await engines()
        const document = (
            <Document>
                <Page>
                    <Image src={fixture('images/lossy-alpha.webp')} />
                    <Image src={fixture('images/lossless-alpha.webp')} />
                    <Image src={fixture('images/animated.webp')} />
                </Page>
            </Document>
        )
        try {
            const [expected, actual] = await Promise.all([
                native.renderDetailed(document),
                wasm.renderDetailed(document),
            ])
            expect(actual.imageDiagnostics).toHaveLength(3)
            expect(actual.imageDiagnostics).toEqual(expected.imageDiagnostics)
            expect(Buffer.compare(actual.pdf, expected.pdf)).toBe(0)
        } finally {
            await Promise.all([native.close(), wasm.close()])
        }
    })

    test('renders OpenType SVG color glyphs like the native backend', async () => {
        const [native, wasm] = await engines({
            fonts: svgGlyphFonts,
            defaultFont: false,
        })
        const document = fixtureDocument('emoji-color-fallback', 'text')
        const [expected, actual] = await Promise.all([
            native.renderDetailed(document),
            wasm.renderDetailed(document),
        ])
        expect(expected.warnings).toEqual([])
        expect(actual.warnings).toEqual([])
        expect(actual.pageCount).toBe(1)
        expect(pdfText(actual.pdf)).toContain('/ShadingType')
        expect(Buffer.compare(actual.pdf, expected.pdf)).toBe(0)
    })

    test('reports the same OpenType SVG glyph limit error in both backends', async () => {
        const both = await engines({
            fonts: svgGlyphFonts,
            defaultFont: false,
            limits: { maxAssetBytes: 1024 },
        })
        const document = fixtureDocument('emoji-color-fallback', 'text')
        await Promise.all(
            both.map(async (engine) => {
                await expect(engine.render(document)).rejects.toMatchObject({
                    code: 'LIMIT_EXCEEDED',
                    message: expect.stringContaining('OpenType SVG glyphs'),
                })
            }),
        )
    })

    test('uses the available static face for bold italic fallback', async () => {
        const [native, wasm] = await engines({
            fonts: [notoSans, fixture('fonts/NotoSansHebrew-Regular.ttf')],
            defaultFont: false,
        })
        const styled = staticFallback('font-bold italic')
        const [regular, nativeStyled, wasmStyled] = await Promise.all([
            native.render(staticFallback()),
            native.render(styled),
            wasm.render(styled),
        ])
        expect(Buffer.compare(nativeStyled, regular)).toBe(0)
        expect(Buffer.compare(wasmStyled, regular)).toBe(0)
    })

    test('matches native for each allowed synthesis of a fallback face', async () => {
        const [native, wasm] = await engines({
            fonts: [notoSans, fixture('fonts/NotoSansHebrew-Regular.ttf')],
            defaultFont: false,
        })
        const variants = ['none', 'weight', 'style', 'weight style'] as const
        const pdfs = await Promise.all(
            variants.map(async (fontSynthesis) => {
                const document = (
                    <Document lang="en">
                        <Page style={{ fontSynthesis }}>
                            <Text className="font-bold italic">
                                Hamburg שלום
                            </Text>
                        </Page>
                    </Document>
                )
                const [expected, actual] = await Promise.all([
                    native.renderDetailed(document),
                    wasm.renderDetailed(document),
                ])
                expect(expected.warnings).toEqual([])
                expect(actual.warnings).toEqual([])
                expect(Buffer.compare(actual.pdf, expected.pdf)).toBe(0)
                return Buffer.from(actual.pdf).toString('base64')
            }),
        )
        expect(new Set(pdfs).size).toBe(variants.length)
    })

    test('renders upright Japanese vertical SVG columns like native', async () => {
        const [native, wasm] = await engines({
            fonts: [fixture('fonts/NotoSansCJKjp-Subset.otf')],
            defaultFont: false,
        })
        const document = (
            <Document lang="ja">
                <Page>
                    <Svg
                        src={new TextDecoder().decode(
                            fixture('text/vertical-cjk.svg'),
                        )}
                    />
                </Page>
            </Document>
        )
        const [expected, actual] = await Promise.all([
            native.renderDetailed(document),
            wasm.renderDetailed(document),
        ])
        expect(expected.warnings).toEqual([])
        expect(actual.warnings).toEqual([])
        expect(actual.pageCount).toBe(1)
        expect(Buffer.compare(actual.pdf, expected.pdf)).toBe(0)
    })

    test('reports unsupported vertical SVG text with horizontal placement', async () => {
        const [native, wasm] = await engines()
        const vertical = verticalSvg('vertical-rl')
        const [horizontal, ...results] = await Promise.all([
            native.renderDetailed(verticalSvg('horizontal-tb')),
            native.renderDetailed(vertical),
            wasm.renderDetailed(vertical),
        ])
        expect(horizontal.warnings).toEqual([])
        for (const result of results) {
            expect(result.warnings).toEqual([
                expect.objectContaining({
                    code: 'UNSUPPORTED_SVG_FEATURE',
                    message: expect.stringContaining('vertical text'),
                }),
            ])
            expect(Buffer.compare(result.pdf, horizontal.pdf)).toBe(0)
        }
    })

    for (const [name, build] of documents) {
        test(`renders the ${name} like the native backend`, async () => {
            // The corpus theme only adds tokens and the corpus fonts keep
            // Noto Sans as the default family; every document uses both.
            const [native, wasm] = await engines({
                fonts: corpusFonts,
                theme: corpusTheme,
            })
            const expected = await native.renderDetailed(build())
            const actual = await wasm.renderDetailed(build())
            expect(actual.pageCount).toBe(expected.pageCount)
            expect(pageCount(actual.pdf)).toBe(expected.pageCount)
            expect(actual.warnings).toEqual(expected.warnings)
            expect(actual.imageDiagnostics).toEqual(expected.imageDiagnostics)
            // Same engine code, same fonts: the same bytes.
            expect(Buffer.compare(actual.pdf, expected.pdf)).toBe(0)
        })
    }

    test('reports the encoding and effective DPI of each raster placement', async () => {
        const rgb = fixture('images/rgb.png')
        const jpeg = fixture('images/photo.jpg')
        const data = Buffer.from(rgb).toString('base64')
        const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40">
            <image width="20" height="10" transform="translate(30 0) rotate(90) scale(2 1)"
                href="data:image/png;base64,${data}"/>
        </svg>`
        const layout = (
            <Document>
                <Page>
                    <Image
                        src={rgb}
                        className="w-[60pt] h-[60pt] object-cover"
                    />
                    <Image src={rgb} className="w-[60pt] h-[10pt]" />
                    <Image src={jpeg} />
                </Page>
                <Page>
                    <Image src={fixture('images/rgba.png')} />
                    <Image src={fixture('images/frames.gif')} />
                    <Svg src={svg} className="w-[30pt] h-[30pt]" />
                </Page>
            </Document>
        )
        const [native, wasm] = await engines()
        try {
            const [expected, actual] = await Promise.all([
                native.renderDetailed(layout),
                wasm.renderDetailed(layout),
            ])
            expect(actual.imageDiagnostics).toEqual(expected.imageDiagnostics)
            expect(actual.pdf).toEqual(expected.pdf)
            expect(actual.imageDiagnostics).toHaveLength(6)
            const [cover, stretch, photo, rgba, gif, nested] =
                actual.imageDiagnostics
            expect(cover).toMatchObject({
                path: 'pages[0].children[0]',
                pageIndex: 0,
                widthPx: 40,
                heightPx: 20,
                effectiveDpiX: 24,
                effectiveDpiY: 24,
                embedding: 'png-pass-through',
            })
            expect(stretch).toMatchObject({
                path: 'pages[0].children[1]',
                effectiveDpiX: 48,
                effectiveDpiY: 144,
                embeddedBytes: cover?.embeddedBytes,
                embedding: 'png-pass-through',
            })
            expect(photo).toMatchObject({
                embeddedBytes: jpeg.byteLength,
                embedding: 'jpeg-pass-through',
            })
            expect(rgba).toMatchObject({ pageIndex: 1, embedding: 'decoded' })
            expect(gif).toMatchObject({ pageIndex: 1, embedding: 'decoded' })
            expect(nested).toMatchObject({
                path: 'pages[1].children[2]',
                pageIndex: 1,
                embedding: 'png-pass-through',
                embeddedBytes: cover?.embeddedBytes,
            })
            expect(nested?.effectiveDpiX).toBeCloseTo(96)
            expect(nested?.effectiveDpiY).toBeCloseTo(192)
        } finally {
            await Promise.all([native.close(), wasm.close()])
        }
    })

    test('resolves a moving contents destination in factories, JSX and React', async () => {
        const [native, wasm] = await engines()
        const entryProps = {
            target: 'terms',
            label: 'Terms & conditions',
            format: 'decimal',
        } as const
        const pageProps = {
            size: { width: 120, height: 56 },
            numbering: { start: 12, format: 'upper-roman' },
            className: 'text-[10pt] leading-[10pt]',
        } as const
        const referenceStyle = { className: 'w-[27pt]' }
        const spacerStyle = { className: 'h-[25pt]' }
        const element = (
            <Document>
                <Page {...pageProps}>
                    <TocEntry {...entryProps} />
                    <Text {...referenceStyle}>
                        See <PageReference target="terms" />
                    </Text>
                    <View {...spacerStyle} />
                    <Text id="terms" role="h1">
                        Terms
                    </Text>
                </Page>
            </Document>
        )
        const entry = tocEntry(entryProps)
        const spacer = view(spacerStyle)
        const heading = text({ id: 'terms', role: 'h1' }, 'Terms')
        const input = makeDocument({}, [
            page(pageProps, [
                entry,
                text(referenceStyle, [
                    'See ',
                    pageReference({ target: 'terms' }),
                ]),
                spacer,
                heading,
            ]),
        ])
        expect(renderToIrSync(element)).toEqual(input)

        const [label, number] = entry.children
        function withNumbers(entryNumber: string, referenceText: string) {
            return makeDocument({}, [
                page(pageProps, [
                    {
                        ...entry,
                        children: [label, { ...number, text: entryNumber }],
                    },
                    text(referenceStyle, referenceText),
                    spacer,
                    heading,
                ]),
            ])
        }
        const firstPass = native.renderSync(withNumbers('?', 'See ?'))
        expect(pageCount(firstPass)).toBe(1)
        const expected = native.renderSync(withNumbers('13', 'See XIII'))
        const results = await Promise.all([
            native.render(input),
            native.render(element),
            wasm.render(element),
            renderToPdf(toReact(element), { engine: native }),
            renderToPdf(toReact(element), { engine: wasm }),
        ])
        for (const pdf of results) {
            expect(Buffer.compare(pdf, expected)).toBe(0)
        }
        expect(pageCount(expected)).toBe(2)
        expect(pdfText(expected)).toContain('/Dest(terms)')
        expect(pdfText(expected)).toContain('/Dests<</Names[(terms)')
        expect(pdfText(expected)).toContain('/Title(Terms)')
    })

    test('renders the React path like the native backend', async () => {
        const [native, wasm] = await engines()
        const element = createReactElement(ReactInvoice, {
            logo: fixture('images/rgb.png'),
        })
        const expected = await renderToPdf(element, { engine: native })
        const actual = await renderToPdf(element, { engine: wasm })
        expect(Buffer.compare(actual, expected)).toBe(0)
        const markup = new TextEncoder().encode(
            '<rpdf-document><rpdf-page><rpdf-row></rpdf-row></rpdf-page></rpdf-document>',
        )
        const error = await internalsOf(wasm)
            .backend.renderMarkup({ markup, assets: [] })
            .catch((caught: unknown) => caught)
        expect((error as Error).message).toStartWith('INVALID_DOCUMENT:')
    })

    test('renders markup at the absolute element depth limit', async () => {
        const wasm = await createEngine({
            backend: 'wasm',
            limits: { maxDepth: 256 },
        })
        const { backend } = internalsOf(wasm)
        const invalidSize = ' size="{&quot;width&quot;:2,&quot;height&quot;:2}"'
        function render(views: number, pageAttributes = '') {
            return backend.renderMarkup({
                markup: new TextEncoder().encode(
                    `<rpdf-document><rpdf-page${pageAttributes}>` +
                        '<rpdf-view>'.repeat(views) +
                        '</rpdf-view>'.repeat(views) +
                        '</rpdf-page></rpdf-document>',
                ),
                assets: [],
            })
        }

        expect(pdfText(await render(254))).toStartWith('%PDF-')
        // An invalid page size also covers dropping the parsed tree on error.
        await expect(render(254, invalidSize)).rejects.toMatchObject({
            rentnerpdf: { code: 'INVALID_DOCUMENT', path: 'pages[0].size' },
        })
        await expect(render(255)).rejects.toMatchObject({
            rentnerpdf: {
                code: 'LIMIT_EXCEEDED',
                path: 'pages[0]' + '.children[0]'.repeat(255),
            },
        })
    })

    test('renderSync renders on the calling thread', async () => {
        const [native, wasm] = await engines({ fonts: [notoSans] })
        const document = fixtureDocument('contract')
        expect(
            Buffer.compare(
                wasm.renderSync(document),
                native.renderSync(document),
            ),
        ).toBe(0)
        expect(
            Buffer.compare(
                wasm.renderSync(document),
                await wasm.render(document),
            ),
        ).toBe(0)
    })

    test('reports warnings and strict errors like the native backend', async () => {
        const document: DocumentInput = {
            pages: [
                { children: [{ t: 'text', text: 'x', className: 'pading-4' }] },
            ],
        }
        const [, wasm] = await engines()
        const { warnings } = await wasm.renderDetailed(document)
        expect(warnings).toEqual([
            expect.objectContaining({
                code: 'UNKNOWN_CLASS',
                className: 'pading-4',
                suggestion: 'p-4',
                path: 'pages[0].children[0]',
            }),
        ])
        const strict = await createEngine({ backend: 'wasm', strict: true })
        expect(() => strict.renderSync(document)).toThrow(
            expect.objectContaining({
                code: 'UNSUPPORTED_CLASS',
                warning: 'UNKNOWN_CLASS',
            }),
        )
    })

    test('maps engine errors to RentnerPdfError with code and path', async () => {
        const [, wasm] = await engines()
        const error = await wasm
            .render({ v: 7, pages: [] })
            .catch((caught: unknown) => caught)
        expect(error).toBeInstanceOf(RentnerPdfError)
        expect(error).toMatchObject({ code: 'INVALID_DOCUMENT', path: 'v' })
        const image = await wasm
            .render({
                pages: [{ children: [{ t: 'image', src: new Uint8Array(4) }] }],
            })
            .catch((caught: unknown) => caught)
        expect(image).toMatchObject({
            code: 'UNSUPPORTED_IMAGE',
            path: 'pages[0].children[0]',
        })
        const font = await createEngine({
            backend: 'wasm',
            fonts: [new Uint8Array(8)],
        }).catch((caught: unknown) => caught)
        expect(font).toMatchObject({ code: 'UNSUPPORTED_FONT' })
    })

    test('names nested decoding errors by field path like the native backend', async () => {
        const both = await engines()
        async function failures(document: unknown) {
            return Promise.all(
                both.map((engine) =>
                    // Invalid on purpose: fields the IR does not have.
                    engine
                        .render(document as DocumentInput)
                        .catch((caught: unknown) => caught),
                ),
            )
        }
        const cases = [
            {
                document: {
                    pages: [
                        {
                            children: [
                                { t: 'text', text: 'x' },
                                {
                                    t: 'view',
                                    children: [
                                        { t: 'text', text: 'y', colour: 'red' },
                                    ],
                                },
                            ],
                        },
                    ],
                },
                path: 'pages[0].children[1].children[0].colour',
                message: 'unknown field `colour`',
            },
            {
                document: {
                    pages: [
                        {
                            children: [
                                {
                                    t: 'table',
                                    children: [
                                        {
                                            t: 'row',
                                            children: [
                                                { t: 'cell', colSpan: 'two' },
                                            ],
                                        },
                                    ],
                                },
                            ],
                        },
                    ],
                },
                path: 'pages[0].children[0].children[0].children[0].colSpan',
                message: 'invalid value "two", expected a whole number',
            },
            {
                // The version comes first: a newer document names its
                // version, not the first field or kind this engine lacks.
                document: {
                    v: 7,
                    pages: [{ children: [{ t: 'chart' }] }],
                    futureField: true,
                },
                path: 'v',
                message: 'IR version 7 is not supported',
            },
        ]
        const results = await Promise.all(
            cases.map(async ({ document }) => failures(document)),
        )
        for (const [index, { path, message }] of cases.entries()) {
            const [native, wasm] = results[index] ?? []
            expect(native).toBeInstanceOf(RentnerPdfError)
            expect(native).toMatchObject({ code: 'INVALID_DOCUMENT', path })
            expect((native as Error).message).toContain(message)
            expect(wasm).toBeInstanceOf(RentnerPdfError)
            expect((wasm as Error).message).toBe((native as Error).message)
            expect(wasm).toMatchObject({ code: 'INVALID_DOCUMENT', path })
        }
    })

    test('reads escaped JSON and late tags on both backends', async () => {
        const [native, wasm] = await engines()
        const bytes = new TextEncoder()
        const normalized = bytes.encode(
            '{"v":1,"meta":{"title":"Café 😀","xmp":[{"namespace":"https://example.com/archive/","prefix":"archive","properties":[{"name":"amount","value":-12.5}]}]},"pages":[{"children":[{"t":"text","style":{"fontSize":12},"text":"Café"}]}]}',
        )
        const escaped = bytes.encode(
            String.raw`{"v":1,"meta":{"title":"Caf\u00e9 \uD83D\uDE00","xmp":[{"namespace":"https:\/\/example.com\/archive\/","prefix":"archive","properties":[{"name":"amount","value":-125e-1}]}]},"pages":[{"children":[{"style":{"fontSize":8,"fontSize":1.2e1},"text":"Caf\u00e9","\u0074":"text"}]}]}`,
        )
        const expected = internalsOf(native).backend.renderSync({
            ir: normalized,
            assets: [],
        })
        for (const engine of [native, wasm]) {
            const pdf = internalsOf(engine).backend.renderSync({
                ir: escaped,
                assets: [],
            })
            expect(Buffer.compare(pdf, expected)).toBe(0)
        }
    })

    test('keeps JSON byte columns and version priority on both backends', async () => {
        const both = await engines()
        const bytes = new TextEncoder()
        const invalid = bytes.encode(
            '{"v":1,"meta":{\n  "title":"\u00e9\\q"\n},"pages":[{}]}',
        )
        const future = bytes.encode(
            '{"futureField":[1e9999],"v":18446744073709551615,"pages":[{}]}',
        )
        await Promise.all(
            both.map(async (engine) => {
                const { backend } = internalsOf(engine)
                const invalidJson = await backend
                    .render({ ir: invalid, assets: [] })
                    .catch((caught: unknown) => toRentnerPdfError(caught))
                expect(invalidJson).toMatchObject({
                    code: 'INVALID_DOCUMENT',
                    message: expect.stringContaining(
                        'invalid escape at line 2 column 15',
                    ),
                })
                const invalidVersion = await backend
                    .render({ ir: future, assets: [] })
                    .catch((caught: unknown) => toRentnerPdfError(caught))
                expect(invalidVersion).toMatchObject({
                    code: 'INVALID_DOCUMENT',
                    path: 'v',
                    message: expect.stringContaining(
                        'IR version 18446744073709551615 is not supported',
                    ),
                })
            }),
        )
    })

    test('locates the JSX source of a field error like the native backend', async () => {
        const both = await engines()
        const errors = both.map((engine) => {
            try {
                engine.renderSync(
                    <Document>
                        <Page>
                            <View>
                                {/* A number where the IR wants a string. */}
                                <Text className={4 as unknown as string}>
                                    x
                                </Text>
                            </View>
                        </Page>
                    </Document>,
                )
            } catch (caught) {
                return caught
            }
            return undefined
        })
        for (const error of errors) {
            expect(error).toMatchObject({
                code: 'INVALID_DOCUMENT',
                path: 'pages[0].children[0].children[0].className',
            })
            expect(error).toHaveProperty('source.fileName')
            expect((error as RentnerPdfError).source?.fileName).toContain(
                'parity.test.tsx',
            )
        }
    })

    // The one intended difference between the backends: only the native
    // engine draws letterheads again for a standard (Cargo feature
    // `letterhead-redraw`); without a standard both embed them.
    test('refuses letterheads in documents with a standard, unlike the native backend', async () => {
        const [native, wasm] = await engines()
        const embedded = await native.render(letter())
        expect(Buffer.compare(await wasm.render(letter()), embedded)).toBe(0)
        for (const standard of ['pdf-a-3b', 'pdf-ua-1'] as const) {
            // eslint-disable-next-line no-await-in-loop -- one standard after another
            const drawn = await native.render(letter(standard))
            expect(pageCount(drawn)).toBe(1)
            // eslint-disable-next-line no-await-in-loop -- one standard after another
            const refused = await wasm
                .render(letter(standard))
                .catch((caught: unknown) => caught)
            expect(refused).toBeInstanceOf(RentnerPdfError)
            expect(refused).toMatchObject({
                code: 'UNSUPPORTED_LETTERHEAD',
                path: 'pages[0].letterhead',
            })
            expect((refused as RentnerPdfError).message).toContain(
                'render this document with the native engine',
            )
        }
    })

    test('reports the first font error when creating an engine', async () => {
        const options = {
            backend: 'wasm',
            defaultFont: false,
            limits: { maxFontBytes: 10 },
        } as const
        const invalid = Uint8Array.of(0)
        const oversized = new Uint8Array(11)
        await expect(
            createEngine({ ...options, fonts: [invalid, oversized] }),
        ).rejects.toMatchObject({ code: 'UNSUPPORTED_FONT' })
        await expect(
            createEngine({ ...options, fonts: [oversized, invalid] }),
        ).rejects.toMatchObject({
            code: 'LIMIT_EXCEEDED',
            message: 'font has 11 bytes, the limit is 10',
        })
    })

    test('checks the actual WASM font view before copying', async () => {
        const oversized = new Uint8Array(11)
        Object.defineProperty(oversized, 'byteLength', { value: 1 })
        await expect(
            createEngine({
                backend: 'wasm',
                defaultFont: false,
                fonts: [oversized],
                limits: { maxFontBytes: 10 },
            }),
        ).rejects.toMatchObject({
            code: 'LIMIT_EXCEEDED',
            message: 'font has 11 bytes, the limit is 10',
        })

        const buffer = new Uint8Array(notoSans.byteLength + 1)
        buffer.set(notoSans, 1)
        const font = buffer.subarray(1)
        Object.defineProperty(font, 'length', { value: 0 })
        const engine = await createEngine({
            backend: 'wasm',
            defaultFont: false,
            fonts: [font],
        })
        try {
            const pdf = engine.renderSync({
                pages: [{ children: [{ t: 'text', text: 'Font view' }] }],
            })
            expect(pageCount(pdf)).toBe(1)
        } finally {
            await engine.close()
        }
    })

    test('refuses oversized documents like the native backend', async () => {
        // The WASM backend checks the sizes before it copies the document
        // into WebAssembly memory, with the engine's messages.
        const image = await limitFailures({
            pages: [{ children: [{ t: 'image', src: new Uint8Array(17) }] }],
        })
        expect(image[1]).toBe(image[0])
        expect(image[0]).toBe('assets have 17 bytes, the limit is 16')
        const input = await limitFailures({
            pages: [{ children: [{ t: 'text', text: 'x'.repeat(200) }] }],
        })
        expect(input[1]).toBe(input[0])
        expect(input[0]).toMatch(/^input has \d+ bytes, the limit is 200$/)
    })

    test('shares ASCII and Latin-1 shaping results across cold and warm backends', async () => {
        const [native, wasm] = await engines()
        const document = (
            <Document lang="de-DE">
                <Page>
                    <Text>{'Invoice 19%\r\nParty 7 & Co.'}</Text>
                    <Text>{'Grüße aus Köln\u00a0© 2026'}</Text>
                </Page>
            </Document>
        )
        const expected = native.renderSync(document)
        expect(Buffer.compare(wasm.renderSync(document), expected)).toBe(0)
        const results = await Promise.all([
            native.render(document),
            native.render(document),
            wasm.render(document),
        ])
        for (const pdf of results) {
            expect(Buffer.compare(pdf, expected)).toBe(0)
        }
    })

    test('registers the bundled default fonts as bytes', async () => {
        const wasm = await createEngine({ backend: 'wasm' })
        const pdf = await wasm.render({
            pages: [
                {
                    children: [
                        {
                            t: 'text',
                            text: 'Grüße',
                            className: 'font-bold italic',
                        },
                    ],
                },
            ],
        })
        expect(pdfText(pdf)).toContain('NotoSans-BoldItalic')
    })
})
