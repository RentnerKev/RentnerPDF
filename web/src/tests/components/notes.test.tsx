// Notes in both runtimes and as nodes, and what the viewer reads of them.
import { describe, expect, test } from 'bun:test'
import { createElement as react, type ReactNode } from 'react'
import {
    ButtonField,
    Cell,
    cell,
    Document,
    document,
    Footer,
    Header,
    keep,
    Keep,
    link,
    Link,
    Note,
    note,
    Page,
    page,
    PageNumber,
    render,
    renderDetailed,
    renderToIrSync,
    Row,
    row,
    Table,
    table,
    Text,
    text,
    TextField,
    View,
    view,
} from '../../index.ts'
import type { NodeInput, PageInput } from '../../ir/Types/input.types.ts'
import type { PdfNode } from '../../jsx/Types/element.types.ts'
import * as React from '../../react.ts'
import { openPdf } from '../../viewer.ts'
import { same } from '../same-bytes.ts'
import { settle } from '../settle.ts'

const size = { width: 300, height: 300 }

function firstPage(children: PdfNode): PageInput {
    const { pages } = renderToIrSync(
        <Document>
            <Page size={size}>{children}</Page>
        </Document>,
    )
    const [first] = pages
    if (first === undefined) throw new Error('no page')
    return first
}

function childrenOf(children: PdfNode): readonly NodeInput[] | undefined {
    return firstPage(children).children
}

async function message(children: PdfNode): Promise<string> {
    const element = (
        <Document>
            <Page>{children}</Page>
        </Document>
    )
    return String(await settle(render(element)))
}

/** The comments that the viewer finds on every page. */
async function commentsOf(pdf: Uint8Array) {
    const opened = await openPdf(pdf)
    try {
        const pages = await Promise.all(
            Array.from({ length: opened.pageCount }, async (_, index) =>
                opened.getPageContent(index),
            ),
        )
        return pages.map(({ comments = [] }) => comments)
    } finally {
        opened.close()
    }
}

describe('where a note is', () => {
    test('in a text it stays between its words', () => {
        expect(
            childrenOf(
                <Text>
                    Total
                    <Note title="Kim" color="#fde68a" date="2026-12-30">
                        Check {2} rows
                    </Note>{' '}
                    and{' '}
                    <Text className="font-bold">
                        more<Note>b</Note>
                    </Text>
                </Text>,
            ),
        ).toEqual([
            {
                t: 'text',
                text: [
                    'Total',
                    {
                        t: 'note',
                        text: 'Check 2 rows',
                        title: 'Kim',
                        color: '#fde68a',
                        date: '2026-12-30',
                    },
                    ' and ',
                    {
                        t: 'span',
                        className: 'font-bold',
                        text: ['more', { t: 'note', text: 'b' }],
                    },
                ],
            },
        ])
    })

    test('as a child of a page or box it is apart from the nodes', () => {
        const content = <Text>a</Text>
        const node = text('a')
        const notes = [{ text: '1' }, { text: '2' }]
        const children = [<Note>1</Note>, content, <Note>2</Note>]
        expect(firstPage(children)).toEqual({ size, children: [node], notes })
        expect(childrenOf(<View>{children}</View>)).toEqual([
            { t: 'view', children: [node], notes },
        ])
        const nodes = [note('1'), node, note('2')]
        const href = 'https://example.com'
        expect(
            childrenOf([
                <View>{children}</View>,
                <Link href={href}>{children}</Link>,
                <Keep>{children}</Keep>,
            ]),
        ).toEqual([view({}, nodes), link({ href }, nodes), keep({}, nodes)])
    })

    test('in a cell it goes with the text, or into the corner', () => {
        const nodes = childrenOf(
            <Table>
                <Row>
                    <Cell>
                        Desk<Note>a</Note>
                    </Cell>
                    <Cell>
                        <Note>b</Note>
                    </Cell>
                    <Cell>
                        <Text>Chair</Text>
                        <Note>c</Note>
                    </Cell>
                </Row>
            </Table>,
        )
        const cells = [
            cell({}, ['Desk', note('a')]),
            cell({}, note('b')),
            cell({}, [text('Chair'), note('c')]),
        ]
        expect(cells).toEqual([
            {
                t: 'cell',
                children: [text(['Desk', { t: 'note', text: 'a' }])],
            },
            { t: 'cell', notes: [{ text: 'b' }] },
            { t: 'cell', children: [text('Chair')], notes: [{ text: 'c' }] },
        ])
        expect(nodes).toEqual([table({}, [row({}, cells)])])
    })

    test('in a header or footer it gets a box around it', () => {
        const { header, footer } = firstPage([
            <Header>
                <Note>a</Note>
            </Header>,
            <Text>x</Text>,
        ])
        expect(header).toEqual(view({}, [note('a')]))
        expect(footer).toBeUndefined()
        const { pages } = renderToIrSync(
            <Document>
                <Page header={<Note>b</Note>} footer={<Text>c</Text>} />
            </Document>,
        )
        expect(pages[0]).toEqual({
            header: { t: 'view', notes: [{ text: 'b' }] },
            footer: { t: 'text', text: 'c' },
        } as PageInput)
    })

    test('elsewhere it is an error that says so', async () => {
        expect(
            await message(
                <Table>
                    <Note>a</Note>
                </Table>,
            ),
        ).toContain('<Note>')
        expect(
            await message(
                <Note>
                    <Text>a</Text>
                </Note>,
            ),
        ).toContain('<Note> contains only text; found <Text>')
        expect(await message(<Note>{''}</Note>)).toContain(
            'a note needs a text',
        )
        expect(
            await message(
                <Text>
                    a<Note color="transparent">b</Note>
                </Text>,
            ),
        ).toContain('color')
        const nested: Record<string, unknown> = { children: <Note>a</Note> }
        expect(
            await message(<TextField name="a" label="A" {...nested} />),
        ).toContain('a form field cannot have a note')
        expect(
            await message(
                <ButtonField name="a" label="A" action="reset">
                    <Note>a</Note>
                </ButtonField>,
            ),
        ).toContain('a form field cannot have a note')
    })
})

describe('note()', () => {
    test('writes dates as ISO strings and leaves out what is not set', () => {
        expect(note('a')).toEqual({ text: 'a' })
        expect(note(12)).toEqual({ text: '12' })
        expect(note({ title: undefined, date: new Date(0) }, 'a')).toEqual({
            text: 'a',
            date: '1970-01-01T00:00:00.000Z',
        })
    })
})

const own = [
    <Header>
        <Text>
            Page <PageNumber />
            <Note>Header</Note>
        </Text>
    </Header>,
    <Note title="Kim">Page</Note>,
    <Text>
        Total
        <Note color="#fde68a" date="2026-12-30">
            {'One\nTwo'}
        </Note>
    </Text>,
    <View className="mt-4 h-20 border">
        <Note>Box</Note>
        <Text>Inside</Text>
    </View>,
    <Table>
        <Row>
            <Cell>
                Desk<Note>Cell text</Note>
            </Cell>
            <Cell>
                <Note>Cell</Note>
            </Cell>
        </Row>
    </Table>,
    <Footer>
        <Note>Footer</Note>
    </Footer>,
]

/** The same page as React elements. */
function inReact(): ReactNode {
    return [
        react(
            React.Header,
            { key: 1 },
            react(
                React.Text,
                null,
                'Page ',
                react(React.PageNumber),
                react(React.Note, null, 'Header'),
            ),
        ),
        react(React.Note, { key: 2, title: 'Kim' }, 'Page'),
        react(
            React.Text,
            { key: 3 },
            'Total',
            react(
                React.Note,
                { color: '#fde68a', date: '2026-12-30' },
                'One\nTwo',
            ),
        ),
        react(
            React.View,
            { key: 4, className: 'mt-4 h-20 border' },
            react(React.Note, null, 'Box'),
            react(React.Text, null, 'Inside'),
        ),
        react(
            React.Table,
            { key: 5 },
            react(
                React.Row,
                null,
                react(
                    React.Cell,
                    null,
                    'Desk',
                    react(React.Note, null, 'Cell text'),
                ),
                react(React.Cell, null, react(React.Note, null, 'Cell')),
            ),
        ),
        react(React.Footer, { key: 6 }, react(React.Note, null, 'Footer')),
    ]
}

describe('a rendered note', () => {
    test('is the same from both runtimes and from nodes', async () => {
        const meta = { title: 'Notes', lang: 'en', tagged: true }
        const [fromOwn, fromReact, fromNodes] = await Promise.all([
            render(
                <Document {...meta}>
                    <Page size={size}>{own}</Page>
                </Document>,
            ),
            React.renderToPdf(
                react(
                    React.Document,
                    meta,
                    react(React.Page, { size }, inReact()),
                ),
            ),
            render(
                document(meta, [
                    page(
                        {
                            size,
                            header: view({}, [
                                text([
                                    'Page ',
                                    { t: 'pageNumber' },
                                    note('Header'),
                                ]),
                            ]),
                            footer: view({}, [note('Footer')]),
                        },
                        [
                            note({ title: 'Kim' }, 'Page'),
                            text([
                                'Total',
                                note(
                                    { color: '#fde68a', date: '2026-12-30' },
                                    'One\nTwo',
                                ),
                            ]),
                            view({ className: 'mt-4 h-20 border' }, [
                                note('Box'),
                                text('Inside'),
                            ]),
                            table({}, [
                                row({}, [
                                    cell({}, ['Desk', note('Cell text')]),
                                    cell({}, note('Cell')),
                                ]),
                            ]),
                        ],
                    ),
                ]),
            ),
        ])
        expect(same(fromOwn, fromReact)).toBe(true)
        expect(same(fromOwn, fromNodes)).toBe(true)
        const [comments] = await commentsOf(fromOwn)
        expect(comments?.map((comment) => comment.text).toSorted()).toEqual([
            'Box',
            'Cell',
            'Cell text',
            'Footer',
            'Header',
            'One\nTwo',
            'Page',
        ])
        const found = comments?.find((comment) => comment.text === 'Page')
        expect(found).toMatchObject({ x: 276, y: 12, width: 12, height: 12 })
    })

    test('is on the page of its text, and once in a table header', async () => {
        const rows = Array.from({ length: 30 }, (_, index) => (
            <Row>
                <Cell>
                    Row {index}
                    {index === 25 && <Note>Row 25</Note>}
                </Cell>
            </Row>
        ))
        const pdf = await render(
            <Document>
                <Page size={size}>
                    <Table repeatHeader>
                        <Row header>
                            <Cell>
                                Head<Note>Head</Note>
                            </Cell>
                        </Row>
                        {rows}
                    </Table>
                </Page>
            </Document>,
        )
        const pages = await commentsOf(pdf)
        expect(
            pages.map((comments) => comments.map((comment) => comment.text)),
        ).toEqual([['Head'], ['Row 25']])
    })

    test('reports properties that it does not know', async () => {
        const inText: Record<string, unknown> = { author: 'Kim' }
        const inPage: Record<string, unknown> = { size: 12 }
        const element = (
            <Document>
                <Page>
                    <Note {...inPage}>a</Note>
                    <Text>
                        b<Note {...inText}>c</Note>
                    </Text>
                </Page>
            </Document>
        )
        const { warnings } = await renderDetailed(element)
        expect(warnings.map(({ code, path }) => ({ code, path }))).toEqual([
            { code: 'UNKNOWN_PROPERTY', path: 'pages[0].children[0].text[1]' },
            { code: 'UNKNOWN_PROPERTY', path: 'pages[0].notes[0]' },
        ])
        expect(warnings[0]?.message).toContain('<Note>')
        expect(warnings[0]?.message).toContain('author')
    })
})
