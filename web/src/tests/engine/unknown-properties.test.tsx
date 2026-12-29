// `UNKNOWN_PROPERTY`: properties that a component does not know, which the
// type checker misses in JavaScript and in spread props. The own runtime,
// React, the factories and the worker engine report the same.
import { afterAll, beforeAll, describe, expect, test } from 'bun:test'
import {
    Anchor,
    Cell,
    createEngine,
    createInvoice,
    createWorkerEngine,
    Document,
    document,
    Footer,
    Header,
    Image,
    InvoiceAmount,
    InvoiceDate,
    InvoiceLines,
    InvoiceNotes,
    InvoiceParty,
    InvoicePaymentCode,
    InvoicePaymentTerms,
    InvoiceReferences,
    InvoiceTitle,
    InvoiceTotals,
    Keep,
    keep,
    Link,
    link,
    Marker,
    Page,
    page,
    PageBreak,
    PageNumber,
    pageNumber,
    PageReference,
    Row,
    row,
    serveRenderWorker,
    Svg,
    Table,
    table,
    Text,
    text,
    TocEntry,
    TotalPages,
    View,
    view,
} from '../../index.ts'
import type { Engine, RenderWarning, WorkerEngine } from '../../index.ts'
import type { PdfNode } from '../../jsx/Types/element.types.ts'
import * as React from '../../react.ts'
import { createElement as react } from 'react'
import { fixture } from '../fixtures.ts'
import { toReact } from '../react/own-to-react.ts'
import { same } from '../same-bytes.ts'

const png = fixture('images/rgb.png')
const svg = '<svg xmlns="http://www.w3.org/2000/svg" width="9" height="9" />'

const engines: { native?: Engine; worker?: WorkerEngine } = {}

beforeAll(async () => {
    const channel = new MessageChannel()
    serveRenderWorker(channel.port2)
    engines.native = await createEngine({ strict: true })
    engines.worker = await createWorkerEngine({ worker: channel.port1 })
})

afterAll(async () => {
    await Promise.all(Object.values(engines).map((engine) => engine.close()))
})

/** A warning in one line: `pages[0]: <Page> clasName (className)`. */
function short({ code, message, path, suggestion }: RenderWarning): string {
    expect(code).toBe('UNKNOWN_PROPERTY')
    const [, component, name] = /^(<\w+>) ignores `([^`]+)`/.exec(message) ?? []
    const place = path === undefined ? '' : `${path}: `
    const hint = suggestion === undefined ? '' : ` (${suggestion})`
    return `${place}${component} ${name}${hint}`
}

/** What every engine and runtime reports for the document. */
async function reported(input: PdfNode): Promise<string[]> {
    const results = await Promise.all([
        engines.native!.renderDetailed(input as never),
        engines.worker!.renderDetailed(input as never),
        React.renderToPdfDetailed(toReact(input), { engine: engines.native! }),
    ])
    const [own, ...others] = results.map(({ warnings }) => warnings.map(short))
    for (const other of others)
        expect(other.toSorted()).toEqual(own!.toSorted())
    return own!
}

function inPage(children: PdfNode) {
    return (
        <Document>
            <Page>{children}</Page>
        </Document>
    )
}

/** Props that the type checker does not compare with the component. */
function untyped(props: Record<string, unknown>): object {
    return props
}

describe('unknown properties', () => {
    test('name the component, the path and what was meant', async () => {
        const warnings = await reported(
            <Document {...untyped({ language: 'de', autor: 'A' })}>
                <Page {...untyped({ class: 'p-page', Size: 'A4' })}>
                    <Header {...untyped({ onn: 'first' })}>
                        <Text {...untyped({ langg: 'de' })}>Header</Text>
                    </Header>
                    <Footer on="last" {...untyped({ width: 3 })}>
                        <Text>Footer</Text>
                    </Footer>
                    <View {...untyped({ clasName: 'p-2' })}>
                        <Text>
                            Page <PageNumber {...untyped({ formt: 'i' })} />
                            <Text {...untyped({ classname: 'x' })}>inline</Text>
                            <Link
                                href="mailto:a@example.com"
                                {...untyped({ target: '_blank' })}
                            >
                                link
                            </Link>
                        </Text>
                    </View>
                </Page>
            </Document>,
        )
        expect(warnings).toEqual([
            '<Document> language (lang)',
            '<Document> autor (author)',
            'pages[0]: <Page> class (className)',
            'pages[0]: <Page> Size (size)',
            'pages[0].header: <Header> onn (on)',
            'pages[0].header.children[0]: <Text> langg (lang)',
            'pages[0].last.footer: <Footer> width',
            'pages[0].children[0]: <View> clasName (className)',
            'pages[0].children[0].children[0].text[1]: <PageNumber> formt (format)',
            'pages[0].children[0].children[0].text[2]: <Text> classname (className)',
            'pages[0].children[0].children[0].text[3]: <Link> target',
        ])
    })

    test('are found on every component', async () => {
        const x = untyped({ unheard: 1 })
        const warnings = await reported(
            <Document {...x}>
                <Page {...x}>
                    <Image src={png} {...x} />
                    <Svg src={svg} {...x} />
                    <Link href="#a" {...x} />
                    <Anchor id="a" {...x} />
                    <PageBreak {...x} />
                    <Keep {...x} />
                    <Table {...x}>
                        <Row {...x}>
                            <Cell {...x}>1</Cell>
                        </Row>
                    </Table>
                    <Text>
                        <PageNumber {...x} />
                        <PageReference target="a" {...x} />
                        <TotalPages {...x} />
                        <Marker name="m" {...x} />
                    </Text>
                    <TocEntry target="a" label="A" {...x} />
                </Page>
            </Document>,
        )
        expect(warnings).toEqual([
            '<Document> unheard',
            'pages[0]: <Page> unheard',
            ...[
                'Image',
                'Svg',
                'Link',
                'Anchor',
                'PageBreak',
                'Keep',
                'Table',
            ].map(
                (name, index) =>
                    `pages[0].children[${index}]: <${name}> unheard`,
            ),
            'pages[0].children[6].children[0]: <Row> unheard',
            'pages[0].children[6].children[0].children[0]: <Cell> unheard',
            ...['PageNumber', 'PageReference', 'TotalPages', 'Marker'].map(
                (name, index) =>
                    `pages[0].children[7].text[${index}]: <${name}> unheard`,
            ),
            'pages[0].children[8]: <TocEntry> unheard',
        ])
    })

    test('are reported once for the rows of a table', async () => {
        const warnings = await reported(
            inPage(
                <Table
                    data={[{ a: 1 }, { a: 2 }]}
                    columns={[
                        {
                            key: 'a',
                            cell: ({ a }) => (
                                <Cell {...untyped({ width: 3 })}>{a}</Cell>
                            ),
                        },
                    ]}
                />,
            ),
        )
        expect(warnings).toEqual([
            'pages[0].children[0].columns[0].cells[0]: <Cell> width',
        ])
    })

    test('are not `key`, `ref`, `children`, `data-*` or undefined values', async () => {
        const warnings = await reported(
            inPage([
                <View key="a" {...untyped({ ref: null })} data-line-id="7" />,
                <View {...untyped({ onClick: undefined, width: undefined })}>
                    <Text dataset={{ line: 7 }}>Text</Text>
                </View>,
            ]),
        )
        expect(warnings).toEqual([])
    })

    test('explain event handlers', async () => {
        const { warnings } = await engines.native!.renderDetailed(
            inPage(<View {...untyped({ onClick: () => undefined })} />),
        )
        expect(warnings).toEqual([
            {
                code: 'UNKNOWN_PROPERTY',
                message:
                    '<View> ignores `onClick`, because a PDF has no events',
                path: 'pages[0].children[0]',
                source: expect.objectContaining({
                    fileName: expect.stringContaining('unknown-properties'),
                }),
            },
        ])
    })

    test('do not change the PDF', async () => {
        const [plain, extended] = await Promise.all(
            [{}, untyped({ clasName: 'p-8', onClick: 1 })].map((props) =>
                engines.native!.render(
                    inPage(
                        <View {...props}>
                            <Text {...props}>Text</Text>
                        </View>,
                    ),
                ),
            ),
        )
        expect(same(plain!, extended!)).toBe(true)
    })
})

describe('unknown properties of the factories', () => {
    test('are reported, also after a copy of the node', async () => {
        const x = untyped({ clasName: 'p-2' })
        const { warnings } = await engines.native!.renderDetailed(
            document({ title: 'T', ...untyped({ language: 'de' }) }, [
                page({ footer: { ...text(x, 'Footer') }, ...x }, [
                    view(x, [text(['Page ', pageNumber(x)])]),
                    link({ href: 'mailto:a@example.com', ...x }),
                    keep({ withNext: true, ...x }),
                    table(x, [row(x, [])]),
                ]),
            ]),
        )
        expect(warnings.map(short)).toEqual([
            '<Document> language (lang)',
            'pages[0]: <Page> clasName (className)',
            'pages[0].footer: <Text> clasName (className)',
            'pages[0].children[0]: <View> clasName (className)',
            'pages[0].children[0].children[0].text[1]: <PageNumber> clasName',
            'pages[0].children[1]: <Link> clasName (className)',
            'pages[0].children[2]: <Keep> clasName (className)',
            'pages[0].children[3]: <Table> clasName (className)',
            'pages[0].children[3].children[0]: <Row> clasName (className)',
        ])
    })
})

describe('unknown properties of the invoice components', () => {
    const party = {
        address: {
            line1: 'Example Street 1',
            city: 'Berlin',
            postalCode: '10115',
            countryCode: 'DE',
        },
        electronicAddress: { id: 'mail@example.com', scheme: 'EM' },
    }
    const eInvoice = {
        profile: 'EN 16931',
        invoice: createInvoice({
            number: 'INV-1',
            issueDate: '2026-12-01',
            dueDate: '2026-12-19',
            currency: 'EUR',
            seller: { ...party, name: 'Seller', vatId: 'DE123456789' },
            buyer: { ...party, name: 'Buyer' },
            tax: { category: 'S', rate: 19 },
            lines: [
                { name: 'Work', quantity: 1, unitCode: 'HUR', unitPrice: 80 },
            ],
            payment: { iban: 'DE02120300000000202051' },
            notes: ['Note'],
            purchaseOrderReference: 'PO-1',
        }),
    } as const
    const x = untyped({ clasName: 'p-2' })
    const expected = [
        'InvoiceParty',
        'InvoiceLines',
        'InvoiceTotals',
        'InvoicePaymentTerms',
        'InvoicePaymentCode',
        'InvoiceNotes',
        'InvoiceAmount',
        'InvoiceDate',
        'InvoiceReferences',
        'InvoiceTitle',
    ].map(
        (name, index) =>
            `pages[0].children[${index}]: <${name}> clasName (className)`,
    )

    test('are reported in both runtimes', async () => {
        const own = await engines.native!.renderDetailed(
            <Document lang="en" eInvoice={eInvoice}>
                <Page>
                    <InvoiceParty party="seller" {...x} />
                    <InvoiceLines {...x} />
                    <InvoiceTotals {...x} />
                    <InvoicePaymentTerms {...x} />
                    <InvoicePaymentCode {...x} />
                    <InvoiceNotes {...x} />
                    <InvoiceAmount {...x} />
                    <InvoiceDate {...x} />
                    <InvoiceReferences {...x} />
                    <InvoiceTitle {...x} />
                </Page>
            </Document>,
        )
        expect(own.warnings.map(short)).toEqual(expected)
        const inReact = await React.renderToPdfDetailed(
            react(
                React.Document,
                { lang: 'en', eInvoice },
                react(
                    React.Page,
                    null,
                    react(React.InvoiceParty, { party: 'seller', ...x }),
                    react(React.InvoiceLines, x),
                    react(React.InvoiceTotals, x),
                    react(React.InvoicePaymentTerms, x),
                    react(React.InvoicePaymentCode, x),
                    react(React.InvoiceNotes, x),
                    react(React.InvoiceAmount, x),
                    react(React.InvoiceDate, x),
                    react(React.InvoiceReferences, x),
                    react(React.InvoiceTitle, x),
                ),
            ),
            { engine: engines.native! },
        )
        expect(inReact.warnings.map(short)).toEqual(expected)
    })
})
