// `border-collapse`: a table with one line between its cells, all styles and
// their conflicts, borders of rows and of the table, spanning, hidden and
// invisible cells, right-to-left text, a table in a flex row, and a data
// table over several pages with repeated rows and running totals.
import {
    Cell,
    Document,
    Page,
    Row,
    Table,
    type TableColumn,
    Text,
    View,
} from '../../../index.ts'
import type { PdfElement } from '../../../jsx/Types/element.types.ts'

const euro = { minorUnits: 2, decimal: ',', group: '.', suffix: ' €' }

function Heading({ children }: { children: string }): PdfElement {
    return (
        <Text role="h2" className="mt-4 mb-1.5 font-bold keep-with-next">
            {children}
        </Text>
    )
}

function Order(): PdfElement {
    return (
        <Table
            columns={[
                { width: '1fr' },
                { width: '18mm', align: 'right' },
                { width: '26mm', align: 'right', format: euro },
            ]}
            className="border-collapse border-2 border-gray-700"
            cellClassName="border border-gray-400 px-2 py-1"
        >
            <Row header className="border-b-2 border-gray-700 bg-gray-100">
                <Cell>Item</Cell>
                <Cell>Hours</Cell>
                <Cell>Amount</Cell>
            </Row>
            <Row>
                <Cell>Consulting</Cell>
                <Cell>8</Cell>
                <Cell value={120_000} />
            </Row>
            <Row>
                <Cell>Travel expenses, as a flat rate for both days</Cell>
                <Cell />
                <Cell value={14_550} />
            </Row>
            <Row footer className="border-t-3 border-double font-bold">
                <Cell colSpan={2}>Total</Cell>
                <Cell value={134_550} />
            </Row>
        </Table>
    )
}

const conflicts = [
    ['Wider', 'border-r-4 border-sky-600', 'border-l-2 border-red-600'],
    ['Double', 'border-r-4 border-sky-600', 'border-l-4 border-double'],
    ['Dashed', 'border-r-2 border-dotted', 'border-l-2 border-dashed'],
    ['Dotted', 'border-r-3 border-dotted border-teal-600', ''],
    ['Hidden', 'border-hidden', 'border-l-4 border-red-600'],
    ['First', 'border-2 border-sky-600', 'border-2 border-red-600'],
] as const

function Conflicts(): PdfElement {
    return (
        <Table
            columns={[{ width: '1fr' }, { width: '1fr' }]}
            className="border-collapse"
            cellClassName="px-2 py-1"
        >
            {conflicts.map(([name, left, right]) => (
                <Row key={name} className="border-y border-gray-300">
                    <Cell className={left}>{name}</Cell>
                    <Cell className={right}>Next to it</Cell>
                </Row>
            ))}
        </Table>
    )
}

function Spans({ dir }: { dir: 'ltr' | 'rtl' }): PdfElement {
    return (
        <Table
            dir={dir}
            columns={[{ width: 'auto' }, { width: 'auto' }, { width: 'auto' }]}
            className="border-collapse rounded-lg bg-gray-100"
            cellClassName="border-2 border-teal-700 px-2 py-1"
        >
            <Row>
                <Cell rowSpan={2} className="border-s-4">
                    {dir === 'rtl' ? 'שתי שורות' : 'Two rows'}
                </Cell>
                <Cell colSpan={2} className="border-b-red-600">
                    {dir === 'rtl' ? 'שתי עמודות' : 'Two columns'}
                </Cell>
            </Row>
            <Row>
                <Cell>B2</Cell>
                <Cell className="invisible">C2</Cell>
            </Row>
            <Row className="border-4 border-dashed border-amber-600">
                <Cell className="border-0">A3</Cell>
                <Cell className="border-0">B3</Cell>
                <Cell className="hidden">C3</Cell>
            </Row>
        </Table>
    )
}

interface Booking {
    readonly day: string
    readonly text: string
    readonly cents: number
}

const bookings: readonly Booking[] = Array.from({ length: 70 }, (_, index) => ({
    day: `${String((index % 28) + 1).padStart(2, '0')}.10.2026`,
    text: index % 9 === 4 ? 'A booking with a text\nof two lines' : 'Booking',
    cents: ((index * 7_919) % 50_000) + 1_000,
}))

const columns = [
    { key: 'day', header: 'Day', width: '24mm' },
    { key: 'text', header: 'Text', width: '1fr' },
    {
        key: 'cents',
        header: 'Amount',
        width: '28mm',
        align: 'right',
        format: euro,
        sum: true,
    },
] satisfies TableColumn<Booking>[]

/** One line between the cells of tables. */
export function CollapsedBorders(): PdfElement {
    return (
        <Document title="Collapsed borders" lang="en">
            <Page size="A5" className="p-[12mm] text-[9pt] leading-[12pt]">
                <Text role="h1" className="text-sm font-bold">
                    Collapsed borders
                </Text>
                <Heading>One line between cells</Heading>
                <Order />
                <Heading>Which border wins</Heading>
                <Conflicts />
                <Heading>Cells over rows and columns</Heading>
                <View className="flex items-start gap-4">
                    <Spans dir="ltr" />
                    <Spans dir="rtl" />
                </View>
            </Page>
            <Page size="A5" className="p-[12mm] text-[9pt] leading-[12pt]">
                <Table
                    data={bookings}
                    columns={columns}
                    className="border-collapse border-2 border-gray-700"
                    headerClassName="border-b-2 border-gray-700 bg-gray-200 font-bold"
                    cellClassName="border border-gray-400 px-2 py-0.5 whitespace-pre-line"
                    totals={{ label: 'Total', className: 'font-bold' }}
                    runningTotals={{
                        label: 'Subtotal',
                        className: 'border-y-3 border-double italic',
                    }}
                />
            </Page>
        </Document>
    )
}
