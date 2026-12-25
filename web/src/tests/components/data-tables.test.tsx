import { describe, expect, test } from 'bun:test'
import {
    Cell,
    cell,
    createEngine,
    Document,
    document,
    Page,
    page,
    RentnerPdfError,
    renderToIr,
    renderToIrSync,
    Row,
    row as tableRow,
    Table,
    type TableColumn,
    Text,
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

/** The class of a negative amount's custom cell. */
function negative(booking: Booking): string | undefined {
    return booking.cents !== null && booking.cents < 0
        ? 'text-red-700'
        : undefined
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

    test('element rows and custom cells evaluate like the factory', async () => {
        const rows = bookings.slice(0, 3)
        const element = (
            <Document>
                <Page>
                    <Table
                        data={rows}
                        columns={[
                            { key: 'text' },
                            {
                                key: 'cents',
                                sum: true,
                                format,
                                // An async renderer, and `undefined` for a plain cell.
                                cell: async (booking, index) =>
                                    index === 1 ? undefined : (
                                        <Cell className={negative(booking)} />
                                    ),
                            },
                        ]}
                    >
                        <Row header>
                            <Cell colSpan={2}>Konto 4711</Cell>
                        </Row>
                        <Row before={1}>
                            <Cell>Zwischensumme</Cell>
                            <Cell value={0} />
                        </Row>
                    </Table>
                </Page>
            </Document>
        )
        expect(await renderToIr(element)).toEqual(
            document({}, [
                page({}, [
                    table(
                        {
                            data: rows,
                            columns: [
                                { key: 'text' },
                                {
                                    key: 'cents',
                                    sum: true,
                                    format,
                                    cell: (booking, index) =>
                                        index === 1
                                            ? undefined
                                            : cell({
                                                  className: negative(booking),
                                              }),
                                },
                            ],
                        },
                        [
                            tableRow({ header: true }, [
                                cell({ colSpan: 2 }, 'Konto 4711'),
                            ]),
                            tableRow({ before: 1 }, [
                                cell({}, 'Zwischensumme'),
                                cell({ value: 0 }),
                            ]),
                        ],
                    ),
                ]),
            ]),
        )
        expect(() => renderToIrSync(element)).toThrow(
            'renderSync() cannot wait for a promise child',
        )
    })

    test('a column cell renders one Cell', () => {
        expect(() =>
            renderToIrSync(
                <Document>
                    <Page>
                        <Table
                            data={bookings}
                            columns={[
                                { key: 'text', cell: () => <Text>x</Text> },
                            ]}
                        />
                    </Page>
                </Document>,
            ),
        ).toThrow(
            'The `cell` of a data table column returns one <Cell>; column 0 returned <Text>',
        )
    })

    test('no column cell renders after the signal aborts', async () => {
        const controller = new AbortController()
        const rendered: number[] = []
        const error = await renderToIr(
            <Document>
                <Page>
                    <Table
                        data={bookings.slice(0, 5)}
                        columns={[
                            {
                                key: 'text',
                                cell: (_booking, index) => {
                                    rendered.push(index)
                                    if (index === 1) controller.abort()
                                    return <Cell />
                                },
                            },
                        ]}
                    />
                </Page>
            </Document>,
            { signal: controller.signal },
        ).then(
            () => undefined,
            (reason: unknown) => reason,
        )
        expect(error).toMatchObject({ code: 'ABORTED' })
        expect(rendered).toEqual([0, 1])
    })

    test('element rows and custom cells render like the element table', async () => {
        const engine = await createEngine({ backend: 'native' })
        const rows = bookings.slice(0, 60)
        const custom = columns.map((column) =>
            column.key === 'text'
                ? {
                      ...column,
                      cell: (booking: Booking) => (
                          <Cell className="italic">
                              <Text>{booking.text}</Text>
                          </Cell>
                      ),
                  }
                : column,
        )
        const total = rows.reduce(
            (sum, booking) => sum + (booking.cents ?? 0),
            0,
        )
        const data = await engine.renderDetailed(
            <Document>
                <Page className="p-[15mm] text-[9pt]">
                    <Table
                        data={rows}
                        columns={custom}
                        cellClassName="px-1"
                        headerClassName="font-bold border-b"
                        totals={{ label: 'Summe', className: 'border-t' }}
                        runningTotals={totals}
                    >
                        <Row header>
                            <Cell colSpan={3}>Konto 4711</Cell>
                        </Row>
                        <Row before={30} className="bg-gray-100">
                            <Cell colSpan={3}>Monatswechsel</Cell>
                        </Row>
                    </Table>
                </Page>
            </Document>,
        )
        const element = await engine.renderDetailed(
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
                        <Row header>
                            <Cell colSpan={3}>Konto 4711</Cell>
                        </Row>
                        <Row header className="font-bold border-b">
                            <Cell>Datum</Cell>
                            <Cell>Text</Cell>
                            <Cell>Betrag</Cell>
                        </Row>
                        {rows.map((booking, index) => (
                            <>
                                {index === 30 && (
                                    <Row className="bg-gray-100">
                                        <Cell colSpan={3}>Monatswechsel</Cell>
                                    </Row>
                                )}
                                <Row>
                                    <Cell>{booking.date}</Cell>
                                    <Cell className="text-gray-700 italic">
                                        <Text>{booking.text}</Text>
                                    </Cell>
                                    {booking.cents === null ? (
                                        <Cell />
                                    ) : (
                                        <Cell value={booking.cents} />
                                    )}
                                </Row>
                            </>
                        ))}
                        <Row footer className="border-t">
                            <Cell colSpan={2}>Summe</Cell>
                            <Cell value={total} />
                        </Row>
                    </Table>
                </Page>
            </Document>,
        )
        expect(data.pageCount).toBeGreaterThan(1)
        expect(data.warnings).toEqual([])
        expect(data.pageCount).toBe(element.pageCount)
        expect(Buffer.compare(data.pdf, element.pdf)).toBe(0)
    })

    test('reports custom cells with their path', async () => {
        const engine = await createEngine({ backend: 'native' })
        const result = await engine.renderDetailed(
            <Document>
                <Page>
                    <Table
                        data={bookings.slice(0, 1)}
                        columns={[
                            {
                                key: 'text',
                                cell: () => <Cell className="txt-red" />,
                            },
                        ]}
                    />
                </Page>
            </Document>,
        )
        expect(result.warnings).toContainEqual(
            expect.objectContaining({
                code: 'UNKNOWN_CLASS',
                path: 'pages[0].children[0].columns[0].cells[0]',
            }),
        )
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
