// The WebAssembly backend renders the same documents as the native one.
import { describe, expect, test } from 'bun:test'
import {
    createEngine,
    Document,
    type DocumentInput,
    type Engine,
    Image,
    Keep,
    Page,
    PageBreak,
    RentnerPdfError,
    Text,
    View,
} from '../../index.ts'
import { corpusDocuments } from '../corpus/documents.tsx'
import { corpusTheme } from '../corpus/theme.ts'
import { fixture, fixtureDocument, notoSans, pageCount } from '../fixtures.ts'

const engines = async (
    options: Parameters<typeof createEngine>[0] = {},
): Promise<[Engine, Engine]> =>
    Promise.all([
        createEngine({ ...options, backend: 'native' }),
        createEngine({ ...options, backend: 'wasm' }),
    ])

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

const documents: [string, () => DocumentInput | typeof invoice][] = [
    ['hello fixture', () => fixtureDocument('hello')],
    ['contract fixture with images', () => fixtureDocument('contract')],
    ['JSX invoice with every image format', () => invoice],
    // The output corpus (web/src/tests/corpus): native and WebAssembly bytes
    // must match for every document the Rust suites check.
    ...corpusDocuments.map(
        ({ name, element }): [string, () => typeof invoice] => [
            `corpus document ${name}`,
            () => element,
        ],
    ),
]

describe('WebAssembly backend', () => {
    for (const [name, build] of documents) {
        test(`renders the ${name} like the native backend`, async () => {
            // The corpus theme only adds tokens; every document uses it.
            const [native, wasm] = await engines({ theme: corpusTheme })
            const expected = await native.renderDetailed(build())
            const actual = await wasm.renderDetailed(build())
            expect(actual.pageCount).toBe(expected.pageCount)
            expect(pageCount(actual.pdf)).toBe(expected.pageCount)
            expect(actual.warnings).toEqual(expected.warnings)
            // Same engine code, same fonts: the same bytes.
            expect(Buffer.compare(actual.pdf, expected.pdf)).toBe(0)
        })
    }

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
                class: 'pading-4',
                suggestion: 'p-4',
                path: 'pages[0].children[0]',
            }),
        ])
        const strict = await createEngine({ backend: 'wasm', strict: true })
        expect(() => strict.renderSync(document)).toThrow(
            expect.objectContaining({ code: 'UNSUPPORTED_CLASS' }),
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
        expect(new TextDecoder('latin1').decode(pdf)).toContain(
            'NotoSans-BoldItalic',
        )
    })
})
