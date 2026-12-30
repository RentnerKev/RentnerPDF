// Lists through both runtimes and both engines: `<List>` and `<ListItem>`,
// `start`, and the `listitem` role of a `Text`. How markers are placed is
// tested in `core/src/layout/tests/lists.rs`.
import { beforeAll, describe, expect, test } from 'bun:test'
import { createElement as react } from 'react'
import {
    createEngine,
    Document,
    document,
    type Engine,
    Link,
    List,
    list,
    ListItem,
    listItem,
    Note,
    Page,
    page,
    PageNumber,
    pageNumber,
    type PdfNode,
    renderToIrSync,
    Text,
    text,
    View,
    view,
} from '../../index.ts'
import * as React from '../../react.ts'
import { toReact } from '../react/own-to-react.ts'
import { same } from '../same-bytes.ts'

const engines: Partial<Record<'native' | 'wasm', Engine>> = {}

beforeAll(async () => {
    const [native, wasm] = await Promise.all([
        createEngine({ backend: 'native', strict: true }),
        createEngine({ backend: 'wasm', strict: true }),
    ])
    Object.assign(engines, { native, wasm })
})

function onPage(children: PdfNode) {
    return (
        <Document title="Steps" lang="en" standard="pdf-ua-1">
            <Page size="A5" className="p-10">
                {children}
            </Page>
        </Document>
    )
}

const steps = (
    <View role="list" className="list-decimal pl-6" start={3}>
        <Text role="listitem">Open</Text>
        <View role="listitem">
            <Text>Clean</Text>
        </View>
    </View>
)

describe('lists', () => {
    test('a list passes its first number on, and only a list has one', () => {
        expect(renderToIrSync(onPage(steps)).pages[0]?.children).toEqual([
            {
                t: 'view',
                role: 'list',
                className: 'list-decimal pl-6',
                start: 3,
                children: [
                    { t: 'text', role: 'listitem', text: 'Open' },
                    {
                        t: 'view',
                        role: 'listitem',
                        children: [{ t: 'text', text: 'Clean' }],
                    },
                ],
            },
        ])
    })

    test('both runtimes, the functions and both engines give the same PDF', async () => {
        const { native, wasm } = engines
        if (native === undefined || wasm === undefined) throw new Error()
        const own = await native.render(onPage(steps))
        const viaReact = await React.renderToPdf(
            react(
                React.Document,
                { title: 'Steps', lang: 'en', standard: 'pdf-ua-1' },
                react(
                    React.Page,
                    { size: 'A5', className: 'p-10' },
                    react(
                        React.View,
                        {
                            role: 'list',
                            className: 'list-decimal pl-6',
                            start: 3,
                        },
                        react(React.Text, { role: 'listitem' }, 'Open'),
                        react(
                            React.View,
                            { role: 'listitem' },
                            react(React.Text, null, 'Clean'),
                        ),
                    ),
                ),
            ),
            { engine: native },
        )
        const nodes = document(
            { title: 'Steps', lang: 'en', standard: 'pdf-ua-1' },
            [
                page({ size: 'A5', className: 'p-10' }, [
                    view(
                        {
                            role: 'list',
                            className: 'list-decimal pl-6',
                            start: 3,
                        },
                        [
                            text({ role: 'listitem' }, 'Open'),
                            view({ role: 'listitem' }, [text('Clean')]),
                        ],
                    ),
                ]),
            ],
        )
        expect(same(viaReact, own)).toBe(true)
        expect(same(await native.render(nodes), own)).toBe(true)
        expect(same(await wasm.render(onPage(steps)), own)).toBe(true)
    })

    test('a number that a list cannot start with is named', async () => {
        const { native } = engines
        const broken = onPage(
            <View role="list" className="list-decimal" start={1.5}>
                <Text role="listitem">Open</Text>
            </View>,
        )
        await expect(native?.render(broken)).rejects.toThrow('start')
    })
})

/** What the page contains, as the own runtime and the functions build it. */
function contentOf(children: PdfNode) {
    return renderToIrSync(onPage(children)).pages[0]?.children
}

/** Renders the content in both runtimes, and expects the same PDF. */
async function expectSame(children: PdfNode): Promise<void> {
    const { native } = engines
    if (native === undefined) throw new Error('no engine')
    const [own, viaReact] = await Promise.all([
        native.render(onPage(children)),
        React.renderToPdf(toReact(onPage(children)), { engine: native }),
    ])
    expect(same(viaReact, own)).toBe(true)
}

describe('<List>', () => {
    test('has markers and the room for them', () => {
        expect(
            contentOf([
                <List>
                    <ListItem>Filter</ListItem>
                </List>,
                <List ordered start={3} className="ps-8 marker:font-bold">
                    <ListItem>Valve</ListItem>
                </List>,
            ]),
        ).toEqual([
            {
                t: 'view',
                role: 'list',
                className: 'list-disc ps-[2em]',
                children: [
                    {
                        t: 'view',
                        role: 'listitem',
                        children: [{ t: 'text', text: 'Filter' }],
                    },
                ],
            },
            {
                t: 'view',
                role: 'list',
                start: 3,
                className: 'list-decimal ps-[2em] ps-8 marker:font-bold',
                children: [
                    {
                        t: 'view',
                        role: 'listitem',
                        children: [{ t: 'text', text: 'Valve' }],
                    },
                ],
            },
        ])
    })

    test.each([
        ['99 items', { ordered: true }, 99, 'ps-[2em]'],
        ['100 items', { ordered: true }, 100, 'ps-[2.65em]'],
        ['1000 items', { ordered: true }, 1000, 'ps-[3.3em]'],
        ['bullets', {}, 1000, 'ps-[2em]'],
        ['a late start', { ordered: true, start: 98 }, 3, 'ps-[2.65em]'],
        ['a negative start', { ordered: true, start: -10 }, 3, 'ps-[2em]'],
    ])('%s have enough room', (_name, props, count, room) => {
        const items = Array.from({ length: count }, (_, index) => (
            <ListItem key={index}>{index}</ListItem>
        ))
        const inJsx = contentOf(<List {...props}>{items}</List>)
        const nodes = Array.from({ length: count }, (_, index) =>
            listItem({}, index),
        )
        const byFunction = list(props, nodes)
        expect(byFunction.className).toContain(room)
        expect(inJsx).toMatchObject([{ className: byFunction.className }])
    })

    test('counts items in fragments, and no empty children', () => {
        const items = (
            <>
                <ListItem>1</ListItem>
                {[<ListItem>2</ListItem>, null, false]}
            </>
        )
        for (const [start, room] of [
            [98, 'ps-[2em]'],
            [99, 'ps-[2.65em]'],
        ] as const) {
            const [node] =
                contentOf(
                    <List ordered start={start}>
                        {items}
                    </List>,
                ) ?? []
            expect(node).toMatchObject({
                className: `list-decimal ${room}`,
            })
        }
    })

    test.each([
        ['gap-2', {}, true],
        ['text-sm gap-y-[3mm]', {}, true],
        ['', { style: { rowGap: 8 } }, true],
        ['space-y-2', {}, false],
        ['columns-2 gap-4', {}, false],
    ])('a gap works without `flex`: %s', (className, props, isFlex) => {
        const { className: classes } = list({ className, ...props })
        expect(classes?.includes('flex flex-col')).toBe(isFlex)
    })

    test('says where its text belongs', async () => {
        const message =
            'The text of a list must be inside <ListItem>: found "Filter"'
        const broken = onPage(<List>Filter</List>)
        expect(() => renderToIrSync(broken)).toThrow(message)
        await expect(React.renderToPdf(toReact(broken))).rejects.toThrow(
            message,
        )
    })
})

const inner = (
    <List>
        <ListItem>the filter</ListItem>
    </List>
)
const innerNode = list({}, [listItem({}, 'the filter')])

function item(...children: object[]) {
    return [{ t: 'view', role: 'listitem', children }]
}
function paragraph(...parts: unknown[]) {
    return { t: 'text', text: parts.length === 1 ? parts[0] : parts }
}
function span(value: string, rest: object = {}) {
    return { t: 'span', text: value, ...rest }
}

function Part({ name }: { readonly name: string }) {
    return <Text className="font-bold">{name}</Text>
}
function Plain() {
    return 'valve'
}
async function Later() {
    await Promise.resolve()
    return <Part name="late" />
}

describe('<ListItem>', () => {
    test.each<[string, PdfNode, object[]]>([
        ['a number', <ListItem>{7}</ListItem>, item(paragraph('7'))],
        [
            'text before a list',
            <ListItem>Clean these parts:{inner}</ListItem>,
            item(paragraph('Clean these parts:'), innerNode),
        ],
        [
            'text around a list',
            <ListItem>
                Clean {inner}
                and close
            </ListItem>,
            item(paragraph('Clean '), innerNode, paragraph('and close')),
        ],
        [
            'inline runs in its text',
            <ListItem>
                Read <Text role="strong">all</Text> of{' '}
                <Link href="https://example.com">
                    the <Text className="italic">guide</Text>
                </Link>
                , page <PageNumber />
                {inner}
            </ListItem>,
            item(
                paragraph(
                    'Read ',
                    span('all', { role: 'strong' }),
                    ' of ',
                    {
                        t: 'span',
                        href: 'https://example.com',
                        text: ['the ', span('guide', { className: 'italic' })],
                    },
                    ', page ',
                    { t: 'pageNumber' },
                ),
                innerNode,
            ),
        ],
        [
            'text in fragments and lists',
            <ListItem>
                <>{[<Text>One</Text>, [' two']]}</>
            </ListItem>,
            item(paragraph(span('One'), ' two')),
        ],
        [
            'paragraphs without text of its own',
            <ListItem>
                <Text>One</Text>
                <Text id="two">Two</Text>{' '}
                <Link href="#two">
                    <Text>Three</Text>
                </Link>
            </ListItem>,
            item(
                paragraph('One'),
                { t: 'text', id: 'two', text: 'Two' },
                { t: 'view', href: '#two', children: [paragraph('Three')] },
            ),
        ],
        [
            'only a placeholder',
            <ListItem>
                <PageNumber />
            </ListItem>,
            [
                {
                    t: 'view',
                    role: 'listitem',
                    children: [{ t: 'text', text: [{ t: 'pageNumber' }] }],
                },
            ],
        ],
        [
            'paragraphs in a box next to text',
            <ListItem>
                One
                <View>
                    <Text>Two</Text>
                </View>
            </ListItem>,
            item(paragraph('One'), {
                t: 'view',
                children: [paragraph('Two')],
            }),
        ],
        [
            'nothing',
            <ListItem> {null}</ListItem>,
            [{ t: 'view', role: 'listitem' }],
        ],
        [
            'notes',
            <ListItem>
                <Note>A</Note>
                One<Note>B</Note>
                {inner}
                <Note>C</Note>
            </ListItem>,
            [
                {
                    ...item(
                        paragraph('One', { t: 'note', text: 'B' }),
                        innerNode,
                    )[0],
                    notes: [{ text: 'A' }, { text: 'C' }],
                },
            ],
        ],
    ])('holds %s', async (_name, element, expected) => {
        expect(contentOf(element)).toEqual(expected as never)
        await expectSame(<List>{element}</List>)
    })

    test('takes text from components', async () => {
        const native = engines.native!
        const rendered = await native.render(
            onPage(
                <List>
                    <ListItem>
                        The <Part name="filter" /> and the <Later />
                    </ListItem>
                    <ListItem>
                        <Plain />
                    </ListItem>
                </List>,
            ),
        )
        const bold = { className: 'font-bold' }
        const expected = await native.render(
            onPage(
                <List>
                    <ListItem>
                        The <Text {...bold}>filter</Text> and the{' '}
                        <Text {...bold}>late</Text>
                    </ListItem>
                    <ListItem>valve</ListItem>
                </List>,
            ),
        )
        expect(same(rendered, expected)).toBe(true)
        await expectSame(
            <List>
                <ListItem>
                    The <Part name="filter" />
                </ListItem>
                <ListItem>
                    <Plain />
                </ListItem>
            </List>,
        )
    })

    test('the functions give the same nodes', () => {
        const byFunctions = list({ ordered: true, lang: 'en' }, [
            listItem({ className: 'mt-2' }, [
                { text: 'Note' },
                'Clean ',
                { t: 'span', role: 'strong', text: 'these' },
                ' on page ',
                pageNumber(),
                list({}, [listItem({}, 'the filter')]),
                ' ',
                view({}, [text('Then close.')]),
            ]),
        ])
        expect(
            contentOf(
                <List ordered lang="en">
                    <ListItem className="mt-2">
                        <Note>Note</Note>
                        Clean <Text role="strong">these</Text> on page{' '}
                        <PageNumber />
                        {inner}{' '}
                        <View>
                            <Text>Then close.</Text>
                        </View>
                    </ListItem>
                </List>,
            ),
        ).toEqual([byFunctions])
    })

    test.each([
        ['id', <Text id="a">x</Text>, '<Text> does not accept `id`'],
        [
            'dir',
            <Link href="#a" dir="rtl">
                x
            </Link>,
            '<Link> does not accept `dir`',
        ],
    ])('names %s in its text', async (_name, run, message) => {
        const broken = onPage(
            <List>
                <ListItem>One {run}</ListItem>
            </List>,
        )
        expect(() => renderToIrSync(broken)).toThrow(message)
        await expect(React.renderToPdf(toReact(broken))).rejects.toThrow(
            message,
        )
    })

    test('works in both engines', async () => {
        const { native, wasm } = engines
        const element = onPage(
            <List ordered className="gap-2">
                <ListItem>Remove the cover.</ListItem>
                <ListItem>Clean these parts:{inner}</ListItem>
            </List>,
        )
        const [own, inBrowser] = await Promise.all([
            native!.render(element),
            wasm!.render(element),
        ])
        expect(same(inBrowser, own)).toBe(true)
    })
})
