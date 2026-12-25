/** @jsxImportSource @rentnerkev/pdf */
// A data-driven table: the rows travel to the engine as compact columns
// instead of thousands of elements. Amounts are integer cents written by the
// column's number format; running totals carry them across page breaks.
import {
    Document,
    Page,
    PageNumber,
    Table,
    type TableColumn,
    Text,
    TotalPages,
} from '@rentnerkev/pdf'

interface Booking {
    readonly number: number
    readonly date: string
    readonly text: string
    /** Cents; `null` leaves the cell empty. */
    readonly amount: number | null
}

const texts = [
    'Office rent',
    'Electricity',
    'Server maintenance',
    'Licence',
    'Telephone',
    'Travel expenses',
    'Credit note',
    'Postage',
]

function two(value: number): string {
    return String(value).padStart(2, '0')
}

const bookings: readonly Booking[] = Array.from(
    { length: 500 },
    (_, index) => ({
        number: index + 1,
        date: `${two((index % 28) + 1)}.${two((Math.floor(index / 28) % 12) + 1)}.2026`,
        text: texts[(index * 7) % texts.length] ?? '',
        amount: index % 97 === 13 ? null : ((index * 7919) % 200_000) - 60_000,
    }),
)

const columns = [
    { key: 'number', header: 'No.', width: '14mm', align: 'right' },
    { key: 'date', header: 'Date', width: '22mm' },
    { key: 'text', header: 'Text', width: '1fr' },
    {
        key: 'amount',
        header: 'Amount',
        width: '30mm',
        align: 'right',
        sum: true,
        format: { minorUnits: 2, decimal: ',', group: '.', suffix: ' €' },
    },
] satisfies TableColumn<Booking>[]

export default (
    <Document title="Journal 2026" lang="en">
        <Page
            size="A4"
            className="px-[15mm] py-[12mm] text-[8pt]"
            footer={
                <Text className="mt-2 text-right text-gray-500">
                    Page <PageNumber /> of <TotalPages />
                </Text>
            }
        >
            <Text role="h1" className="mb-2 text-[12pt] font-bold">
                Journal 2026
            </Text>
            <Table
                data={bookings}
                columns={columns}
                cellClassName="px-1 py-[1pt]"
                rowClassName="odd:bg-gray-100"
                headerClassName="border-b border-gray-400 font-bold"
                totals={{ label: 'Total', className: 'border-t font-bold' }}
                runningTotals={{
                    carryForwardLabel: 'Carried forward',
                    broughtForwardLabel: 'Brought forward',
                    className: 'bg-gray-50 font-semibold',
                }}
            />
        </Page>
    </Document>
)
