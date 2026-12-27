// `Header` and `Footer` inside a `Page` do the same as its props: the same
// IR and the same bytes, in the PDF and in the live preview, with the own
// JSX runtime, with React and on both engines.
import { afterAll, beforeAll, describe, expect, test } from 'bun:test'
import {
    createEngine,
    Document,
    type Engine,
    Footer,
    Header,
    Marker,
    Page,
    PageNumber,
    type PageVariantName,
    type PdfElement,
    type PdfNode,
    renderToIr,
    renderToIrSync,
    Text,
    TotalPages,
    View,
} from '../../index.ts'
import { renderToPdf, renderToPreview } from '../../react.ts'
import { fixture, pageCount } from '../fixtures.ts'
import { toReact } from '../react/own-to-react.ts'
import { same } from '../same-bytes.ts'

const variants: readonly PageVariantName[] = ['first', 'odd', 'even', 'last']
const headerClass = 'mb-[8mm] border-b text-xs'
const footerClass = 'mt-[6mm] text-right text-xs'

const running = (
    <Text>
        Example Ltd <Marker name="chapter" />
    </Text>
)
const pages = (
    <Text>
        Page <PageNumber /> of <TotalPages />
    </Text>
)

/** Content over several pages, with a chapter on each of them. */
const chapters = ['One', 'Two', 'Three', 'Four', 'Five'].map((title) => (
    <View className="break-after-page">
        <Text role="h1" marker="chapter">
            {title}
        </Text>
        <Text>Content of the chapter {title}</Text>
    </View>
))

function ReportHeader({ on }: { on?: PageVariantName }) {
    return (
        <Header className={headerClass} {...(on !== undefined && { on })}>
            {running}
        </Header>
    )
}

async function ReportFooter() {
    await Promise.resolve()
    return <Footer className={footerClass}>{pages}</Footer>
}

function report(page: PdfNode): PdfElement {
    return (
        <Document title="Report" lang="en">
            {page}
        </Document>
    )
}

const headerView = <View className={headerClass}>{running}</View>
const footerView = <View className={footerClass}>{pages}</View>

const withProps = report(
    <Page size="A5" header={headerView} footer={footerView}>
        {chapters}
    </Page>,
)

interface Case {
    readonly name: string
    readonly components: PdfElement
    readonly props: PdfElement
}

const cases: readonly Case[] = [
    {
        name: 'a header and a footer on every page',
        components: report(
            <Page size="A5">
                <Header className={headerClass}>{running}</Header>
                {chapters}
                <Footer className={footerClass}>{pages}</Footer>
            </Page>,
        ),
        props: withProps,
    },
    {
        name: 'any place among the children, fragments and own components',
        components: report(
            <Page size="A5">
                <>
                    <Footer className={footerClass}>{pages}</Footer>
                </>
                {chapters}
                {[<ReportHeader />]}
            </Page>,
        ),
        props: withProps,
    },
    {
        name: 'one as a component and the other as a prop',
        components: report(
            <Page size="A5" header={headerView}>
                {chapters}
                <Footer className={footerClass}>{pages}</Footer>
            </Page>,
        ),
        props: withProps,
    },
    ...variants.flatMap((on): Case[] => [
        {
            name: `on="${on}"`,
            components: report(
                <Page size="A5">
                    <ReportHeader />
                    <Header on={on}>{pages}</Header>
                    <Footer on={on} className={footerClass}>
                        {pages}
                    </Footer>
                    {chapters}
                </Page>,
            ),
            props: report(
                <Page
                    size="A5"
                    header={headerView}
                    {...{
                        [on]: {
                            header: <View>{pages}</View>,
                            footer: footerView,
                        },
                    }}
                >
                    {chapters}
                </Page>,
            ),
        },
        {
            name: `on="${on}" without children`,
            components: report(
                <Page size="A5">
                    <ReportHeader />
                    <Header on={on} />
                    <Footer className={footerClass}>{pages}</Footer>
                    <Footer on={on} className={footerClass}>
                        {false}
                    </Footer>
                    {chapters}
                </Page>,
            ),
            props: report(
                <Page
                    size="A5"
                    header={headerView}
                    footer={footerView}
                    {...{ [on]: { header: null, footer: null } }}
                >
                    {chapters}
                </Page>,
            ),
        },
    ]),
    {
        name: 'every variant at once, beside letterheads and other props',
        components: report(
            <Page
                size="A5"
                first={{ letterhead: { src: fixture('pdf/letterhead.pdf') } }}
                last={{ header: <Text>Last</Text> }}
            >
                {variants.map((on) => (
                    <Footer on={on}>
                        <Text>{on}</Text>
                    </Footer>
                ))}
                <Header on="first">{running}</Header>
                {chapters}
            </Page>,
        ),
        props: report(
            <Page
                size="A5"
                first={{
                    letterhead: { src: fixture('pdf/letterhead.pdf') },
                    header: <View>{running}</View>,
                    footer: (
                        <View>
                            <Text>first</Text>
                        </View>
                    ),
                }}
                odd={{
                    footer: (
                        <View>
                            <Text>odd</Text>
                        </View>
                    ),
                }}
                even={{
                    footer: (
                        <View>
                            <Text>even</Text>
                        </View>
                    ),
                }}
                last={{
                    header: <Text>Last</Text>,
                    footer: (
                        <View>
                            <Text>last</Text>
                        </View>
                    ),
                }}
            >
                {chapters}
            </Page>,
        ),
    },
    {
        name: 'the props of a view',
        components: report(
            <Page size="A5">
                <Header
                    id="top"
                    lang="de"
                    dir="rtl"
                    style={{ paddingBottom: 12 }}
                    bookmark="Start"
                    data-part="header"
                >
                    {running}
                </Header>
                {chapters}
            </Page>,
        ),
        props: report(
            <Page
                size="A5"
                header={
                    <View
                        id="top"
                        lang="de"
                        dir="rtl"
                        style={{ paddingBottom: 12 }}
                        bookmark="Start"
                        data-part="header"
                    >
                        {running}
                    </View>
                }
            >
                {chapters}
            </Page>,
        ),
    },
]

let native: Engine
let wasm: Engine

beforeAll(async () => {
    native = await createEngine({ backend: 'native' })
    wasm = await createEngine({ backend: 'wasm' })
})

afterAll(async () => {
    await native.close()
    await wasm.close()
})

describe.each(cases)('$name', ({ components, props }) => {
    test('is the IR of the props', () => {
        expect(renderToIrSync(components)).toEqual(renderToIrSync(props))
    })

    test('writes the bytes of the props', async () => {
        const expected = await native.render(props)
        expect(pageCount(expected)).toBe(5)
        for (const engine of [native, wasm]) {
            // eslint-disable-next-line no-await-in-loop -- one render per engine
            const [own, react] = await Promise.all([
                engine.render(components),
                renderToPdf(toReact(components), { engine }),
            ])
            expect(same(own, expected)).toBe(true)
            expect(same(react, expected)).toBe(true)
        }
    })

    test('shows the live preview of the props', async () => {
        const expected = await native.renderPreview(props)
        expect(same(await native.renderPreview(components), expected)).toBe(
            true,
        )
        expect(
            same(
                await renderToPreview(toReact(components), { engine: native }),
                expected,
            ),
        ).toBe(true)
    })
})

describe('regions of a page', () => {
    test('a component of its own can be asynchronous', async () => {
        const components = report(
            <Page size="A5">
                <ReportHeader />
                {chapters}
                <ReportFooter />
            </Page>,
        )
        expect(await renderToIr(components)).toEqual(renderToIrSync(withProps))
    })

    test('every Page has its own', () => {
        const ir = renderToIrSync(
            <Document>
                <Page>
                    <Header>
                        <Text>A</Text>
                    </Header>
                </Page>
                <Page>
                    <Text>Body</Text>
                </Page>
            </Document>,
        )
        expect(ir.pages).toEqual([
            { header: { t: 'view', children: [{ t: 'text', text: 'A' }] } },
            { children: [{ t: 'text', text: 'Body' }] },
        ])
    })

    test('an error of the engine names the place of the component', async () => {
        const error: unknown = await native
            .render(
                <Document>
                    <Page>
                        <Header marker={{ name: 'chapter', value: 'One' }}>
                            {running}
                        </Header>
                    </Page>
                </Document>,
            )
            .catch((caught: unknown) => caught)
        expect(error).toHaveProperty('path', 'pages[0].header.markers')
        expect(error).toHaveProperty(
            'source.fileName',
            expect.stringContaining('page-regions.test.tsx'),
        )
    })

    test('no children and no `on` is no header', () => {
        const ir = renderToIrSync(
            <Document>
                <Page>
                    <Header className="border-b" />
                    <Footer> </Footer>
                </Page>
            </Document>,
        )
        expect(ir.pages).toEqual([{}])
    })
})

const box = (
    <Header>
        <Text>Header</Text>
    </Header>
)
const place = 'Make it a child of <Page>; a fragment or a component'

const failures: readonly (readonly [string, PdfElement, string[]])[] = [
    [
        'a header inside a view',
        report(
            <Page>
                <View>{box}</View>
            </Page>,
        ),
        [
            '<Header> belongs directly inside <Page>; found it inside <View>',
            place,
        ],
    ],
    [
        'a footer inside a text',
        report(
            <Page>
                <Text>
                    <Footer on="last" />
                </Text>
            </Page>,
        ),
        [
            '<Footer on="last"> belongs directly inside <Page>; found it inside <Text>',
            place,
        ],
    ],
    [
        'a header beside the pages',
        report(box),
        [
            '<Header> belongs directly inside <Page>; found it inside <Document>',
            place,
        ],
    ],
    [
        'a header as the value of the prop',
        report(<Page header={<ReportHeader />} />),
        [
            '<Header> belongs directly inside <Page>; found it inside a <Page> header or footer',
            place,
        ],
    ],
    [
        'a footer inside a header',
        report(
            <Page>
                <Header>
                    <Footer />
                </Header>
            </Page>,
        ),
        ['<Footer> belongs directly inside <Page>; found it inside', place],
    ],
    [
        'two headers for every page',
        report(
            <Page>
                {box}
                <Text>Body</Text>
                <ReportHeader />
            </Page>,
        ),
        [
            '<Page> has two headers for the same pages. Keep one <Header>, and leave out the prop `header` of <Page>.',
        ],
    ],
    [
        'two footers for the same pages',
        report(
            <Page>
                <Footer on="odd" />
                <Footer on="odd">
                    <Text>Odd</Text>
                </Footer>
            </Page>,
        ),
        [
            '<Page> has two footers for the same pages. Keep one <Footer on="odd">, and leave out the prop `odd.footer` of <Page>.',
        ],
    ],
    [
        'a header as a component and as a prop',
        report(<Page header={<Text>Header</Text>}>{box}</Page>),
        [
            '<Page> has two headers for the same pages. Keep one <Header>, and leave out the prop `header` of <Page>.',
        ],
    ],
    [
        'a header as a component and removed by a prop',
        report(
            <Page first={{ header: null }}>
                <ReportHeader on="first" />
            </Page>,
        ),
        [
            '<Page> has two headers for the same pages. Keep one <Header on="first">, and leave out the prop `first.header` of <Page>.',
        ],
    ],
    [
        'pages that do not exist',
        report(
            <Page>
                <ReportHeader on={'second' as never} />
            </Page>,
        ),
        [
            '`on` of <Header> is "first", "last", "odd" or "even"; leave it out for every page',
        ],
    ],
]

describe.each(failures)('%s', (_name, element, messages) => {
    test('names the component and says what to do', async () => {
        for (const message of messages) {
            expect(() => renderToIrSync(element)).toThrow(message)
        }
        for (const engine of [native, wasm]) {
            // eslint-disable-next-line no-await-in-loop -- one render per engine
            const error: unknown = await renderToPdf(toReact(element), {
                engine,
            }).catch((caught: unknown) => caught)
            for (const message of messages) {
                expect(String(error)).toContain(message)
            }
            expect(error).toHaveProperty('code', 'INVALID_DOCUMENT')
        }
    })
})
