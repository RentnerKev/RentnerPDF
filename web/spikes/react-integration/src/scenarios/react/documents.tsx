// Normal React file: no pragma, the project's default JSX setup (react-jsx).
import {
    Cell,
    Document,
    Image,
    Page,
    PageNumber,
    Row,
    Table,
    Text,
    TotalPages,
    View,
} from '../../react/index.ts'
import {
    type InvoiceData,
    invoiceColumns,
    type LedgerRow,
    ledgerColumns,
    type Party,
} from '../data.ts'
import { formatCents } from '../format.ts'

// scenario-body: everything below is identical in ../own/documents.tsx.

function Address({ title, party }: { title: string; party: Party }) {
    return (
        <View className="flex flex-col gap-1">
            <Text className="text-xs uppercase text-gray-500">{title}</Text>
            <Text className="font-bold">{party.name}</Text>
            <Text>{party.street}</Text>
            <Text>
                {party.postalCode} {party.city}
            </Text>
            <Text>{party.country}</Text>
        </View>
    )
}

function Footer() {
    return (
        <Text className="text-xs text-right text-gray-500">
            Page <PageNumber /> of <TotalPages />
        </Text>
    )
}

/** S2: one-page invoice with logo, address blocks, 20-row table, footer. */
export function Invoice({ data }: { data: InvoiceData }) {
    const total = data.items.reduce(
        (sum, item) => sum + item.quantity * item.unitCents,
        0,
    )
    return (
        <Document
            title={`Invoice ${data.number}`}
            lang="de-DE"
            author={data.seller.name}
        >
            <Page
                size="A4"
                className="px-[20mm] py-[15mm] text-[10pt]"
                footer={<Footer />}
            >
                <View className="flex flex-row items-start justify-between mb-8">
                    <Image
                        src={data.logo}
                        alt={`${data.seller.name} logo`}
                        className="w-[40mm]"
                    />
                    <View className="text-right">
                        <Text
                            role="h1"
                            className="text-2xl font-bold text-brand"
                        >
                            Invoice
                        </Text>
                        <Text className="text-sm">No. {data.number}</Text>
                        <Text className="text-sm">Date: {data.date}</Text>
                        <Text className="text-sm">Due: {data.dueDate}</Text>
                    </View>
                </View>
                <View className="grid grid-cols-2 gap-8 mb-8">
                    <Address title="From" party={data.seller} />
                    <Address title="Bill to" party={data.buyer} />
                </View>
                <Table
                    columns={invoiceColumns}
                    repeatHeader
                    className="text-sm odd:bg-gray-50"
                >
                    <Row header className="font-bold border-b">
                        {invoiceColumns.map((column) => (
                            <Cell key={column.key}>{column.header}</Cell>
                        ))}
                    </Row>
                    {data.items.map((item, index) => (
                        <Row key={item.sku}>
                            <Cell>{index + 1}</Cell>
                            <Cell>{item.name}</Cell>
                            <Cell className="text-right">{item.quantity}</Cell>
                            <Cell className="text-right">
                                {formatCents(item.unitCents)}
                            </Cell>
                            <Cell className="text-right">
                                {formatCents(item.quantity * item.unitCents)}
                            </Cell>
                        </Row>
                    ))}
                    <Row className="font-bold border-t">
                        <Cell colSpan={4} className="text-right">
                            Total
                        </Cell>
                        <Cell className="text-right">{formatCents(total)}</Cell>
                    </Row>
                </Table>
                <Text className="mt-8 text-sm" style={{ lineHeight: 1.4 }}>
                    {data.notes}
                </Text>
            </Page>
        </Document>
    )
}

/** S4, element-based: 10,000 `Row` elements with five cells each. */
export function LedgerElements({ rows }: { rows: readonly LedgerRow[] }) {
    return (
        <Document title="Account statement" lang="de-DE">
            <Page size="A4" className="p-[15mm] text-[9pt]" footer={<Footer />}>
                <Text role="h1" className="text-xl font-bold mb-4">
                    Account statement
                </Text>
                <Table
                    columns={ledgerColumns}
                    repeatHeader
                    className="text-sm odd:bg-gray-50"
                >
                    <Row header className="font-bold">
                        {ledgerColumns.map((column) => (
                            <Cell key={column.key}>{column.header}</Cell>
                        ))}
                    </Row>
                    {rows.map((row) => (
                        <Row key={row.reference}>
                            <Cell>{row.date}</Cell>
                            <Cell>{row.reference}</Cell>
                            <Cell>{row.description}</Cell>
                            <Cell className="text-right">{row.quantity}</Cell>
                            <Cell className="text-right">
                                {formatCents(row.amountCents)}
                            </Cell>
                        </Row>
                    ))}
                </Table>
            </Page>
        </Document>
    )
}

/** S4, data-driven: rows travel as data, cells are formatted in Rust. */
export function LedgerData({ rows }: { rows: readonly LedgerRow[] }) {
    return (
        <Document title="Account statement" lang="de-DE">
            <Page size="A4" className="p-[15mm] text-[9pt]" footer={<Footer />}>
                <Text role="h1" className="text-xl font-bold mb-4">
                    Account statement
                </Text>
                <Table
                    data={rows}
                    columns={ledgerColumns}
                    repeatHeader
                    className="text-sm odd:bg-gray-50"
                />
            </Page>
        </Document>
    )
}
