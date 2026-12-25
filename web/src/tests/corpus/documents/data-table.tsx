// A data-driven table with 10,000 rows (Phase 2 exit: the 10k-row table
// corpus): text and number columns in the columnar channel, a repeated
// header row, zebra rows, carried-forward and brought-forward rows at every
// page break and a totals footer on the last page. The rows are computed
// from their index, so the document is the same on every run.
import {
    Document,
    Page,
    Table,
    type TableColumn,
    Text,
} from '../../../index.ts'

interface Booking {
    readonly number: string
    readonly date: string
    readonly text: string
    /** Cents; `null` for a booking without amount (an empty cell). */
    readonly amount: number | null
}

const texts = [
    'Miete Büro',
    'Strom',
    'Wartung Server',
    'Lizenz',
    'Telefon',
    'Reisekosten',
    'Gutschrift',
    'Porto',
    'Fortbildung',
    'Hosting',
    'Bürobedarf',
    'Übertrag Kasse',
]

function two(value: number): string {
    return String(value).padStart(2, '0')
}

export const bookings: readonly Booking[] = Array.from(
    { length: 10_000 },
    (_, index) => ({
        number: String(index + 1),
        date: `${two((index % 28) + 1)}.${two((Math.floor(index / 28) % 12) + 1)}.2026`,
        text: texts[(index * 7) % texts.length] ?? '',
        amount: index % 97 === 13 ? null : ((index * 7919) % 200_000) - 60_000,
    }),
)

const columns = [
    { key: 'number', header: 'Nr.', width: '14mm', align: 'right' },
    { key: 'date', header: 'Datum', width: '22mm' },
    {
        key: 'text',
        header: 'Buchungstext',
        width: '1fr',
        className: 'text-gray-700',
    },
    {
        key: 'amount',
        header: 'Betrag',
        width: '28mm',
        align: 'right',
        sum: true,
        format: { minorUnits: 2, decimal: ',', group: '.', suffix: ' €' },
    },
] satisfies TableColumn<Booking>[]

export function DataTable() {
    return (
        <Document title="Journal 2026" lang="de-DE">
            <Page size="A4" className="px-[15mm] py-[12mm] text-[8pt]">
                <Text role="h1" className="mb-2 text-[12pt] font-bold">
                    Journal 2026
                </Text>
                <Table
                    data={bookings}
                    columns={columns}
                    cellClassName="px-1 py-[1pt]"
                    rowClassName="odd:bg-gray-100"
                    headerClassName="font-bold border-b border-gray-400"
                    totals={{ label: 'Summe', className: 'font-bold border-t' }}
                    runningTotals={{
                        carryForwardLabel: 'Übertrag',
                        broughtForwardLabel: 'Übertrag',
                        className: 'font-semibold bg-gray-50',
                    }}
                />
            </Page>
        </Document>
    )
}
