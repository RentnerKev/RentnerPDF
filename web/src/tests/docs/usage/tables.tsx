// Snippets of docs/usage.md: element and data-driven tables.
import { createEngine, Document, Page } from '@rentnerkev/pdf'

// #region element-table
import { Cell, Row, Table } from '@rentnerkev/pdf'

const euro = { minorUnits: 2, decimal: ',', group: '.', suffix: ' €' }

const items = (
    <Table
        columns={[
            { width: '1fr' },
            { width: '20mm', align: 'right' },
            { width: '30mm', align: 'right', sum: true, format: euro },
        ]}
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
        footer={{ label: 'Total', className: 'border-t font-bold' }}
        runningTotals={{
            carryForwardLabel: 'Carried forward',
            broughtForwardLabel: 'Brought forward',
            className: 'italic',
        }}
        className="text-xs"
    />
)
// #endregion data-table

const engine = await createEngine()
const result = await engine.renderDetailed(
    <Document>
        <Page size="A4" className="p-page">
            {items}
            {ledger}
        </Page>
    </Document>,
)

export { result }
