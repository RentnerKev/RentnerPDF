// Snippets of docs/usage.md: element and data-driven tables.
import { createEngine, Document, Page } from '@rentnerkev/pdf'

// #region element-table
import { Cell, numberFormat, Row, Table } from '@rentnerkev/pdf'

const euro = numberFormat('de-DE', 'EUR')

const items = (
    <Table
        columns={[
            { width: '1fr' },
            { width: '20mm', align: 'right' },
            { width: '30mm', align: 'right', sum: true, format: euro },
        ]}
        runningTotals="Subtotal"
        cellClassName="px-2 py-1"
        className="text-sm"
    >
        <Row header className="border-b font-bold">
            <Cell>Item</Cell>
            <Cell>Qty</Cell>
            <Cell>Amount</Cell>
        </Row>
        <Row className="odd:bg-gray-50">
            <Cell>Consulting</Cell>
            <Cell>8</Cell>
            <Cell value={120_000} />
        </Row>
        <Row className="odd:bg-gray-50">
            <Cell colSpan={2}>Travel expenses (flat rate)</Cell>
            <Cell value={14_550} />
        </Row>
        <Row footer className="border-t font-bold">
            <Cell colSpan={2}>Total</Cell>
            <Cell value={134_550} />
        </Row>
    </Table>
)
// #endregion element-table

// #region data-table
import type { TableColumn } from '@rentnerkev/pdf'

interface Booking {
    readonly date: string
    readonly text: string
    readonly cents: number
}

const bookings: Booking[] = Array.from({ length: 2_000 }, (_, index) => ({
    date: `2026-${String((index % 12) + 1).padStart(2, '0')}-01`,
    text: `Booking ${index + 1}`,
    cents: ((index * 7_919) % 50_000) - 10_000,
}))

const columns = [
    { key: 'date', header: 'Date', width: '25mm' },
    { key: 'text', header: 'Text', width: '1fr' },
    {
        key: 'cents',
        header: 'Amount',
        width: '30mm',
        align: 'right',
        sum: true,
        format: euro,
    },
] satisfies TableColumn<Booking>[]

const ledger = (
    <Table
        data={bookings}
        columns={columns}
        cellClassName="px-2 py-0.5"
        headerClassName="bg-gray-100 font-bold"
        rowClassName="odd:bg-gray-50"
        totals={{ label: 'Total', className: 'border-t font-bold' }}
        runningTotals={{
            carryForwardLabel: 'Carried forward',
            broughtForwardLabel: 'Brought forward',
            className: 'italic',
        }}
        className="text-xs"
    />
)
// #endregion data-table

// #region data-table-rows
import { type PdfNode, Text } from '@rentnerkev/pdf'

const statementColumns = [
    { key: 'date', header: 'Date', width: '25mm' },
    {
        key: 'text',
        header: 'Text',
        width: '1fr',
        cell: (booking) => (
            <Cell>
                <Text className="font-bold">{booking.text}</Text>
                <Text className="text-gray-500">Booked {booking.date}</Text>
            </Cell>
        ),
    },
    {
        key: 'cents',
        header: 'Amount',
        width: '30mm',
        align: 'right',
        sum: true,
        format: euro,
        // `null` keeps the plain cell; a cell without children restyles it.
        cell: (booking) =>
            booking.cents < 0 ? <Cell className="text-red-700" /> : null,
    },
] satisfies TableColumn<Booking, PdfNode>[]

const statement = (
    <Table
        data={bookings.slice(0, 100)}
        columns={statementColumns}
        cellClassName="px-2 py-0.5"
        headerClassName="font-bold"
        totals={{ label: 'Total', className: 'border-t font-bold' }}
        splitRows
    >
        <Row header className="bg-gray-100">
            <Cell colSpan={3}>Account 4711</Cell>
        </Row>
        <Row before={50} className="italic">
            <Cell colSpan={3}>Second half</Cell>
        </Row>
        <Row footer>
            <Cell colSpan={3}>All amounts in euros.</Cell>
        </Row>
    </Table>
)
// #endregion data-table-rows

// #region border-collapse
const grid = (
    <Table
        columns={[{ width: '1fr' }, { width: '30mm', align: 'right' }]}
        className="border-collapse border-2 border-gray-700"
        cellClassName="border border-gray-400 px-2 py-1"
    >
        <Row header className="border-b-2 border-gray-700 font-bold">
            <Cell>Item</Cell>
            <Cell>Hours</Cell>
        </Row>
        <Row>
            <Cell>Consulting</Cell>
            <Cell>8</Cell>
        </Row>
        <Row>
            <Cell>Support</Cell>
            <Cell>3</Cell>
        </Row>
    </Table>
)
// #endregion border-collapse

const engine = await createEngine()
const result = await engine.renderDetailed(
    <Document>
        <Page size="A4" className="p-page">
            {items}
            {ledger}
            {statement}
            {grid}
        </Page>
    </Document>,
)

export { result }
