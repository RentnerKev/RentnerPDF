// Images behind pages, boxes, rows and cells: the property in both runtimes
// and the factories, the sources it takes and what a wrong one says.
import { afterAll, beforeAll, describe, expect, test } from 'bun:test'
import {
    type BackgroundSource,
    Cell,
    cell,
    createEngine,
    Document,
    document,
    type Engine,
    Footer,
    Header,
    Keep,
    keep,
    Link,
    link,
    Page,
    page,
    type PdfElement,
    RentnerPdfError,
    Row,
    row,
    Table,
    table,
    Text,
    text,
    TocEntry,
    View,
    view,
} from '../../index.ts'
import { encodeDocument } from '../../engine/encode.ts'
import type { DocumentInput } from '../../ir/Types/input.types.ts'
import { renderToPdf } from '../../react.ts'
import { fixture } from '../fixtures.ts'
import { toReact } from '../react/own-to-react.ts'
import { same } from '../same-bytes.ts'

const photo = fixture('images/photo.jpg')
const dots =
    '<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><circle cx="4" cy="4" r="1" fill="#0f766e"/></svg>'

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

/** Every place that takes a background. */
function everywhere(source: BackgroundSource): PdfElement {
    return (
        <Document>
            <Page size="A5" className="bg-cover p-4" background={photo}>
                <Header background={dots} className="h-6">
                    <Text>Header</Text>
                </Header>
                <Footer on="first" background={dots} className="h-6" />
                <View background={source} className="h-12 bg-center" />
                <Link href="#end" background={source} className="h-12">
                    <Text>Link</Text>
                </Link>
                <Keep background={source} className="h-12">
                    <Text>Kept</Text>
                </Keep>
                <Table>
                    <Row header background={dots}>
                        <Cell>Head</Cell>
                        <Cell background={source}>Cell</Cell>
                    </Row>
                    <Row>
                        <Cell>1</Cell>
                        <Cell background={dots} className="bg-no-repeat">
                            2
                        </Cell>
                    </Row>
                </Table>
                <Table
                    data={[{ name: 'Paper' }, { name: 'Ink' }]}
                    columns={[
                        { key: 'name', header: 'Name' },
                        {
                            key: 'name',
                            header: 'Note',
                            cell: () => <Cell background={dots}>Own</Cell>,
                        },
                    ]}
                />
                <View id="end" />
                <TocEntry target="end" label="End" background={dots} />
            </Page>
        </Document>
    )
}

describe('background', () => {
    test.each(['native', 'wasm'] as const)(
        'both runtimes make the same file with the %s engine',
        async (name) => {
            const pdf = await engine(name).render(everywhere(photo))
            const other = await renderToPdf(toReact(everywhere(photo)), {
                engine: engine(name),
            })
            expect(same(pdf, other)).toBe(true)
        },
    )

    test('the engines make the same file', async () => {
        const [native, wasm] = await Promise.all(
            (['native', 'wasm'] as const).map((name) =>
                engine(name).render(everywhere(dots)),
            ),
        )
        expect(same(native!, wasm!)).toBe(true)
    })

    test('factories take it like JSX', async () => {
        const nodes = document({}, [
            page({ background: photo }, [
                view({ background: dots, className: 'h-12' }),
                link({ href: 'https://example.com', background: dots }, [
                    text('Link'),
                ]),
                keep({ background: dots }, [text('Kept')]),
                table({}, [
                    row({ background: dots }, [
                        cell({ background: photo }, 'Cell'),
                    ]),
                ]),
            ]),
        ])
        const elements = (
            <Document>
                <Page background={photo}>
                    <View background={dots} className="h-12" />
                    <Link href="https://example.com" background={dots}>
                        <Text>Link</Text>
                    </Link>
                    <Keep background={dots}>
                        <Text>Kept</Text>
                    </Keep>
                    <Table>
                        <Row background={dots}>
                            <Cell background={photo}>Cell</Cell>
                        </Row>
                    </Table>
                </Page>
            </Document>
        )
        const [first, second] = await Promise.all([
            engine('native').render(nodes),
            engine('native').render(elements),
        ])
        expect(same(first, second)).toBe(true)
    })

    test('a source is one asset, however often it is used', () => {
        const input: DocumentInput = {
            pages: [
                {
                    background: photo,
                    children: [
                        { t: 'view', background: dots },
                        { t: 'svg', src: dots, alt: '' },
                        { t: 'view', background: photo, children: [] },
                    ],
                },
            ],
        }
        const { ir, assets } = encodeDocument(input)
        expect(assets).toHaveLength(2)
        expect(JSON.parse(new TextDecoder().decode(ir))).toMatchObject({
            pages: [
                {
                    background: 0,
                    children: [
                        { t: 'view', background: 1 },
                        { t: 'svg', asset: 1 },
                        { t: 'view', background: 0 },
                    ],
                },
            ],
        })
        // The encoder never changes the caller's document.
        expect(input.pages[0]?.background).toBe(photo)
    })

    test('takes data URLs and bytes', async () => {
        const base64 = Buffer.from(dots).toString('base64')
        const sources = [
            dots,
            new TextEncoder().encode(dots),
            new TextEncoder().encode(dots).buffer,
            `data:image/svg+xml;base64,${base64}`,
            `data:image/svg+xml,${encodeURIComponent(dots)}`,
        ]
        const [first, ...others] = await Promise.all(
            sources.map((source) =>
                engine('native').render(
                    <Document>
                        <Page background={source} />
                    </Document>,
                ),
            ),
        )
        for (const other of others) expect(same(first!, other)).toBe(true)
    })
})

function wrong(background: unknown): PdfElement {
    return (
        <Document>
            <Page>
                <View />
                <View background={background as string} />
            </Page>
        </Document>
    )
}

async function failure(render: () => Promise<unknown>) {
    try {
        await render()
    } catch (error) {
        if (error instanceof RentnerPdfError) return error
        throw error
    }
    throw new Error('the render did not fail')
}

describe('a wrong background', () => {
    test.each([
        ['a color', '#f1f5f9'],
        ['a path', './photo.jpg'],
        ['a URL', 'https://example.com/photo.jpg'],
        ['a number', 7],
    ])('%s says what it takes', async (_name, background) => {
        const own = await failure(() =>
            engine('native').render(wrong(background)),
        )
        expect(own.code).toBe('INVALID_DOCUMENT')
        expect(own.message).toContain(
            'background must be SVG markup, the bytes of an image or SVG file',
        )
        expect(own.message).toContain('use a class such as bg-slate-100')
        expect(own.path).toBe('pages[0].children[1].background')

        const react = await failure(() =>
            renderToPdf(toReact(wrong(background)), {
                engine: engine('native'),
            }),
        )
        expect(react.code).toBe('INVALID_DOCUMENT')
        expect(react.message).toContain('use a class such as bg-slate-100')
    })

    test('a broken data URL shows a right one', async () => {
        const error = await failure(() =>
            engine('native').render(wrong('data:image/png;base64,*')),
        )
        expect(error.message).toContain('background')
        expect(error.message).toContain('data:image/png;base64,…')
    })

    test('a broken image names its box', async () => {
        const error = await failure(() =>
            engine('native').render(wrong(new Uint8Array([1, 2, 3]))),
        )
        expect(error.code).toBe('UNSUPPORTED_IMAGE')
        expect(error.path).toBe('pages[0].children[1].background')
    })
})

function withHeader(header: PdfElement): PdfElement {
    return (
        <Document>
            <Page>
                {header}
                <Text>Content</Text>
            </Page>
        </Document>
    )
}

test('a header needs only an image', async () => {
    const nodes = withHeader(<Header background={dots} className="h-6" />)
    const [own, react, full, none] = await Promise.all([
        engine('native').render(nodes),
        renderToPdf(toReact(nodes), { engine: engine('native') }),
        engine('native').render(
            withHeader(
                <Header background={dots} className="h-6">
                    <View />
                </Header>,
            ),
        ),
        engine('native').render(withHeader(<Header className="h-6" />)),
    ])
    expect(same(own, react)).toBe(true)
    expect(own.length).toBeGreaterThan(none.length)
    expect(own.length).toBe(full.length)
})

test('a link in a text has no image', async () => {
    const nodes = (
        <Document>
            <Page>
                <Text>
                    See{' '}
                    <Link href="https://example.com" background={dots}>
                        this
                    </Link>
                </Text>
            </Page>
        </Document>
    )
    const message = '<Link> does not accept `background` inside <Text>'
    const own = await failure(() => engine('native').render(nodes))
    expect(own.message).toContain(message)
    const react = await failure(() =>
        renderToPdf(toReact(nodes), { engine: engine('native') }),
    )
    expect(react.message).toContain(message)
})

test('a class for an image without one warns', async () => {
    const { warnings } = await engine('native').renderDetailed(
        <Document>
            <Page>
                <View className="bg-cover" />
            </Page>
        </Document>,
    )
    expect(warnings).toMatchObject([
        { code: 'NO_EFFECT', path: 'pages[0].children[0]' },
    ])
    expect(warnings[0]?.message).toContain('background')
})
