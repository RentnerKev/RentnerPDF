import { describe, expect, test } from 'bun:test'
import {
    Cell,
    cell,
    createEngine,
    Document,
    document,
    Image,
    Page,
    page,
    RentnerPdfError,
    renderToIrSync,
    Row,
    row,
    Table,
    table,
    Text,
    text,
    View,
} from '../../index.ts'

const logo = new Uint8Array([0x89, 0x50, 0x4e, 0x47])

const columns = [
    { width: '1fr' },
    {
        width: '30mm',
        align: 'right' as const,
        sum: true,
        format: { minorUnits: 2, decimal: ',', group: '.', suffix: ' €' },
    },
]

const totals = {
    carryForwardLabel: 'Übertrag',
    broughtForwardLabel: 'Übertrag',
    className: 'font-bold',
}

function Invoice({ items }: { items: readonly [string, number][] }) {
    return (
        <Document>
            <Page>
                <Table
                    columns={columns}
                    cellClassName="px-2 py-1"
                    repeatFooter={false}
                    runningTotals={totals}
                    className="text-sm"
                >
                    <Row header className="font-bold">
                        <Cell>Item</Cell>
                        <Cell>Amount</Cell>
                    </Row>
                    {items.map(([name, cents]) => (
                        <Row className="odd:bg-gray-50">
                            <Cell>{name}</Cell>
                            <Cell value={cents} />
                        </Row>
                    ))}
                    <Row footer>
                        <Cell colSpan={2} className="text-right">
                            <Text>Total</Text>
                        </Cell>
                    </Row>
                </Table>
            </Page>
        </Document>
    )
}

describe('Table, Row and Cell', () => {
    test('evaluate to the same IR as the factories', () => {
        const items: [string, number][] = [
            ['Coffee', 1250],
            ['Tea', 990],
        ]
        expect(renderToIrSync(<Invoice items={items} />)).toEqual(
            document({}, [
                page({}, [
                    table(
                        {
                            columns,
                            cellClassName: 'px-2 py-1',
                            repeatFooter: false,
                            runningTotals: totals,
                            className: 'text-sm',
                        },
                        [
                            row({ header: true, className: 'font-bold' }, [
                                cell({}, 'Item'),
                                cell({}, 'Amount'),
                            ]),
                            ...items.map(([name, cents]) =>
                                row({ className: 'odd:bg-gray-50' }, [
                                    cell({}, name),
                                    cell({ value: cents }),
                                ]),
                            ),
                            row({ footer: true }, [
                                cell({ colSpan: 2, className: 'text-right' }, [
                                    text('Total'),
                                ]),
                            ]),
                        ],
                    ),
                ]),
            ]),
        )
    })

    test('cells turn strings and numbers into one text node', () => {
        const ir = renderToIrSync(
            <Document>
                <Page>
                    <Table>
                        <Row>
                            <Cell>
                                Order {7} of {'2026'}
                            </Cell>
                            <Cell rowSpan={2} role="th" lang="de">
                                <Image src={logo} />
                            </Cell>
                            <Cell> </Cell>
                        </Row>
                    </Table>
                </Page>
            </Document>,
        )
        expect(ir.pages[0]?.children?.[0]).toEqual({
            t: 'table',
            children: [
                {
                    t: 'row',
                    children: [
                        {
                            t: 'cell',
                            children: [{ t: 'text', text: 'Order 7 of 2026' }],
                        },
                        {
                            t: 'cell',
                            rowSpan: 2,
                            role: 'th',
                            lang: 'de',
                            children: [{ t: 'image', src: logo }],
                        },
                        { t: 'cell' },
                    ],
                },
            ],
        })
    })

    test('rows belong to tables and cells to rows', () => {
        const render = (node: unknown) => () =>
            renderToIrSync(
                <Document>
                    <Page>{node}</Page>
                </Document>,
            )
        const message = (node: unknown): string => {
            try {
                render(node)()
            } catch (error) {
                expect(error).toBeInstanceOf(RentnerPdfError)
                expect(error).toHaveProperty('code', 'INVALID_DOCUMENT')
                return error instanceof Error ? error.message : ''
            }
            throw new Error('expected an error')
        }
        expect(message(<Row />)).toContain(
            '<Row> must be a direct child of <Table>; found it inside <Page>',
        )
        expect(
            message(
                <Table>
                    <Cell />
                </Table>,
            ),
        ).toContain(
            '<Cell> must be a direct child of <Row>; found it inside <Table>',
        )
        expect(
            message(
                <Table>
                    <View />
                </Table>,
            ),
        ).toContain('<Table> children are <Row> elements; found <View>')
        expect(
            message(
                <Table>
                    <Row>
                        <Text>x</Text>
                    </Row>
                </Table>,
            ),
        ).toContain('<Row> children are <Cell> elements; found <Text>')
        expect(
            message(
                <Table>
                    <Row>
                        <Cell>
                            text <Text>and a node</Text>
                        </Cell>
                    </Row>
                </Table>,
            ),
        ).toContain('Text must be inside <Text>')
        expect(message(<Table>loose text</Table>)).toContain(
            'Text must be inside <Text>',
        )
    })

    test('render with repeated headers, totals and warnings from the engine', async () => {
        const engine = await createEngine({ backend: 'native' })
        const items = Array.from(
            { length: 120 },
            (_, index): [string, number] => [
                `Item ${index + 1}`,
                100 * (index + 1),
            ],
        )
        const result = await engine.renderDetailed(<Invoice items={items} />)
        expect(result.pageCount).toBeGreaterThan(1)
        expect(result.warnings).toEqual([])
    })

    test('engine errors on table fields carry the JSX source', async () => {
        const engine = await createEngine({ backend: 'native' })
        const element = (
            <Document>
                <Page>
                    <Table>
                        <Row header footer>
                            <Cell>x</Cell>
                        </Row>
                    </Table>
                </Page>
            </Document>
        )
        const error = await engine.render(element).then(
            () => undefined,
            (caught: unknown) => caught,
        )
        expect(error).toBeInstanceOf(RentnerPdfError)
        expect(error).toHaveProperty('code', 'INVALID_DOCUMENT')
        expect(error).toHaveProperty('path', 'pages[0].children[0].children[0]')
        expect(error).toHaveProperty('source.fileName')
        expect(
            String((error as { source: { fileName: string } }).source.fileName),
        ).toContain('tables.test.tsx')
    })
})
