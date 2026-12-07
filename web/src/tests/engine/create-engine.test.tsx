import { describe, expect, test } from 'bun:test'
import {
    createContext,
    createEngine,
    Document,
    type DocumentInput,
    Page,
    RentnerPdfError,
    renderToIrSync,
    Text,
    useContext,
    View,
} from '../../index.ts'
import { fixtureDocument, notoSans, pdfText } from '../fixtures.ts'
import { lineOf } from '../source-lines.ts'

const font = notoSans

const hello: DocumentInput = {
    meta: { title: 'Hello world' },
    pages: [{ children: [{ t: 'text', text: 'Hello, world!' }] }],
}

const Accent = createContext('text-black')

function Greeting({ name }: { name: string }) {
    return <Text className={useContext(Accent)}>Hello, {name}!</Text>
}

async function Customer() {
    const name = await Promise.resolve('world')
    return <Greeting name={name} />
}

async function Later() {
    return <Text>later</Text>
}

const helloElement = (
    <Document title="Hello world">
        <Page>
            <Accent value="text-ink">
                <Greeting name="world" />
            </Accent>
        </Page>
    </Document>
)

describe('createEngine', () => {
    test('renders a document without an explicit IR version', async () => {
        const engine = await createEngine({ fonts: [font] })
        const pdf = await engine.render(hello)
        expect(pdf).toBeInstanceOf(Uint8Array)
        expect(pdfText(pdf)).toStartWith('%PDF-')
    })

    test('async and sync rendering produce identical bytes', async () => {
        const engine = await createEngine({ fonts: [font] })
        const contract = fixtureDocument('contract')
        const asyncPdf = await engine.render(contract)
        expect(Buffer.compare(asyncPdf, engine.renderSync(contract))).toBe(0)
    })

    test('rejects IR v0 with the version error', async () => {
        const engine = await createEngine({ fonts: [font] })
        const invalid = { ...hello, v: 0 }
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

describe('rendering elements', () => {
    test('render, renderDetailed and renderSync evaluate JSX first', async () => {
        const engine = await createEngine({ fonts: [font] })
        const fromIr = await engine.render(renderToIrSync(helloElement))
        const fromJsx = await engine.render(helloElement)
        expect(pdfText(fromJsx)).toStartWith('%PDF-')
        expect(Buffer.compare(fromJsx, fromIr)).toBe(0)
        expect(Buffer.compare(engine.renderSync(helloElement), fromIr)).toBe(0)
        const detailed = await engine.renderDetailed(helloElement)
        expect(detailed.pageCount).toBe(1)
        expect(Buffer.compare(detailed.pdf, fromIr)).toBe(0)
    })

    test('async components load data before the native render', async () => {
        const engine = await createEngine({ fonts: [font] })
        const pdf = await engine.render(
            <Document title="Hello world">
                <Page>
                    <Accent value="text-ink">
                        <Customer />
                    </Accent>
                </Page>
            </Document>,
        )
        expect(Buffer.compare(pdf, await engine.render(helloElement))).toBe(0)
    })

    test('renderSync rejects async components', async () => {
        const engine = await createEngine({ fonts: [font] })
        expect(() =>
            engine.renderSync(
                <Document>
                    <Page>
                        <Later />
                    </Page>
                </Document>,
            ),
        ).toThrow(
            expect.objectContaining({
                code: 'INVALID_DOCUMENT',
                message: expect.stringContaining(
                    'renderSync() cannot render the async component <Later>',
                ),
            }),
        )
    })

    test('engine errors point at the JSX source of the node', async () => {
        const engine = await createEngine({ defaultFont: false })
        const element = (
            <Document>
                <Page>
                    <View>
                        <Text>No font</Text> {/* marker: no font */}
                    </View>
                </Page>
            </Document>
        )
        const error = await engine
            .render(element)
            .catch((caught: unknown) => caught)
        expect(error).toBeInstanceOf(RentnerPdfError)
        expect(error).toMatchObject({
            code: 'FONT_NOT_FOUND',
            path: 'pages[0].children[0].children[0]',
            source: {
                fileName: import.meta.path,
                lineNumber: lineOf(import.meta.path, 'marker: no font'),
                columnNumber: 25,
            },
        })
        expect(String(error)).toContain(
            `(at pages[0].children[0].children[0], ${import.meta.path}:${lineOf(import.meta.path, 'marker: no font')}:25)`,
        )
        expect(() => engine.renderSync(element)).toThrow(
            expect.objectContaining({
                source: expect.objectContaining({
                    lineNumber: lineOf(import.meta.path, 'marker: no font'),
                }),
            }),
        )
    })

    test('warnings point at the JSX source of the node', async () => {
        const engine = await createEngine({ fonts: [font] })
        const result = await engine.renderDetailed(
            <Document>
                <Page className="p-4">
                    <Text className="pading-4">Typo</Text> {/* marker: typo */}
                </Page>
            </Document>,
        )
        expect(result.warnings).toEqual([
            {
                code: 'UNKNOWN_CLASS',
                message: 'unknown class',
                path: 'pages[0].children[0]',
                className: 'pading-4',
                suggestion: 'p-4',
                source: {
                    fileName: import.meta.path,
                    lineNumber: lineOf(import.meta.path, 'marker: typo'),
                    columnNumber: 21,
                },
            },
        ])
    })
})
