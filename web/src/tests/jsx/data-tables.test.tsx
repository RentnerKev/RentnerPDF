import { describe, expect, test } from 'bun:test'
import {
    Cell,
    createEngine,
    Document,
    document,
    Page,
    page,
    RentnerPdfError,
    renderToIrSync,
    Row,
    Table,
    type TableColumn,
    table,
} from '../../index.ts'

interface Booking {
    readonly date: string
    readonly text: string
    readonly cents: number | null
}

const bookings: Booking[] = Array.from({ length: 150 }, (_, index) => ({
    date: `${String((index % 28) + 1).padStart(2, '0')}.12.2026`,
    text: index % 4 === 0 ? 'Überweisung Miete' : 'Lastschrift',
    cents: index % 9 === 4 ? null : index * 1_234 - 50_000,
}))

const format = { minorUnits: 2, decimal: ',', group: '.', suffix: ' €' }

const columns = [
    { key: 'date', header: 'Datum', width: '25mm' },
    { key: 'text', header: 'Text', width: '1fr', className: 'text-gray-700' },
    {
        key: 'cents',
        header: 'Betrag',
        width: '30mm',
        align: 'right',
        sum: true,
        format,
    },
] satisfies TableColumn<Booking>[]

const totals = {
    carryForwardLabel: 'Übertrag',
    broughtForwardLabel: 'Übertrag',
    className: 'font-bold',
}

function Ledger({ rows }: { rows: readonly Booking[] }) {
    return (
        <Document>
            <Page className="p-[15mm] text-[9pt]">
                <Table
                    data={rows}
                    columns={columns}
                    cellClassName="px-1"
                    rowClassName="odd:bg-gray-50"
                    headerClassName="font-bold border-b"
                    totals={{ label: 'Summe', className: 'border-t' }}
                    runningTotals={totals}
                />
            </Page>
        </Document>
    )
}

/** The same ledger as an element table. */
function ElementLedger({ rows }: { rows: readonly Booking[] }) {
    const total = rows.reduce((sum, row) => sum + (row.cents ?? 0), 0)
    return (
        <Document>
            <Page className="p-[15mm] text-[9pt]">
                <Table
                    columns={columns.map((column) => ({
                        width: column.width,
                        align: column.align,
                        sum: column.sum,
                        format: column.format,
                    }))}
                    cellClassName="px-1"
                    repeatFooter={false}
                    runningTotals={totals}
                >
                    <Row header className="font-bold border-b">
                        <Cell>Datum</Cell>
                        <Cell>Text</Cell>
                        <Cell>Betrag</Cell>
                    </Row>
                    {rows.map((row) => (
                        <Row className="odd:bg-gray-50">
                            <Cell>{row.date}</Cell>
                            <Cell className="text-gray-700">{row.text}</Cell>
                            {row.cents === null ? (
                                <Cell />
                            ) : (
                                <Cell value={row.cents} />
                            )}
                        </Row>
                    ))}
                    <Row footer className="border-t">
                        <Cell colSpan={2}>Summe</Cell>
                        <Cell value={total} />
                    </Row>
                </Table>
            </Page>
        </Document>
    )
}

describe('Table with data and columns', () => {
    test('evaluates to the same IR as the factory', () => {
        const rows = bookings.slice(0, 2)
        expect(renderToIrSync(<Ledger rows={rows} />)).toEqual(
            document({}, [
                page({ className: 'p-[15mm] text-[9pt]' }, [
                    table({
                        data: rows,
                        columns,
                        cellClassName: 'px-1',
                        rowClassName: 'odd:bg-gray-50',
                        headerClassName: 'font-bold border-b',
                        totals: { label: 'Summe', className: 'border-t' },
                        runningTotals: totals,
                    }),
                ]),
            ]),
        )
    })

    test('keeps the rows as data until the encoder writes the channel', () => {
        const ir = renderToIrSync(<Ledger rows={bookings} />)
        const node = ir.pages[0]?.children?.[0]
        expect(node).toMatchObject({ t: 'table', data: bookings })
        expect(node).not.toHaveProperty('children')
    })

    test('a data table takes no children', () => {
        expect(() =>
            renderToIrSync(
                <Document>
                    <Page>
                        {/* @ts-expect-error This verifies the runtime error for an invalid data table. */}
                        <Table data={bookings} columns={columns}>
                            <Row />
                        </Table>
                    </Page>
                </Document>,
            ),
        ).toThrow('<Table> has no children; found <Row>')
    })

    test('renders like the equivalent element table, byte for byte', async () => {
        const engine = await createEngine({ backend: 'native' })
        const data = await engine.renderDetailed(<Ledger rows={bookings} />)
        const element = await engine.renderDetailed(
            <ElementLedger rows={bookings} />,
        )
        expect(data.pageCount).toBeGreaterThan(2)
        expect(data.warnings).toEqual([])
        expect(data.pageCount).toBe(element.pageCount)
        expect(Buffer.compare(data.pdf, element.pdf)).toBe(0)
    })

    test('reports invalid cells with their row, key and JSX source', async () => {
        const engine = await createEngine({ backend: 'native' })
        const rows = [{ date: 'x', text: 'y', cents: 1.5 }]
        const error = await engine.render(<Ledger rows={rows} />).then(
            () => undefined,
            (rejection: unknown) => rejection,
        )
        expect(error).toBeInstanceOf(RentnerPdfError)
        expect(error).toHaveProperty('code', 'INVALID_DOCUMENT')
        expect(error).toHaveProperty(
            'path',
            'pages[0].children[0].data[0].cents',
        )
        expect((error as RentnerPdfError).source?.fileName).toEndWith(
            'data-tables.test.tsx',
        )
    })

    test('reports table breaks as wrap diagnostics with the JSX source', async () => {
        const engine = await createEngine({ backend: 'native' })
        const result = await engine.renderDetailed(<Ledger rows={bookings} />)
        const breaks = result.diagnostics.filter(
            (diagnostic) => diagnostic.reason === 'DOES_NOT_FIT',
        )
        expect(breaks).toHaveLength(result.pageCount - 1)
        for (const diagnostic of breaks) {
            expect(diagnostic.path).toStartWith(
                'pages[0].children[0].children[',
            )
            expect(diagnostic.source?.fileName).toEndWith(
                'data-tables.test.tsx',
            )
        }
    })

    test('reports class problems at the column', async () => {
        const engine = await createEngine({ backend: 'native' })
        const result = await engine.renderDetailed(
            <Document>
                <Page>
                    <Table
                        data={bookings}
                        columns={[{ key: 'text', className: 'txt-red' }]}
                    />
                </Page>
            </Document>,
        )
        expect(result.warnings).toEqual([
            expect.objectContaining({
                code: 'UNKNOWN_CLASS',
                path: 'pages[0].children[0].columns[0]',
            }),
        ])
    })
})
