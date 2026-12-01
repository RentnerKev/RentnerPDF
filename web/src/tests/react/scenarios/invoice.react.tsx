// An S2-like invoice written once for both JSX paths: this file and
// invoice.own.tsx differ only in the pragma and the imports above the
// marker (scenario parity test). All names and numbers are placeholders.
/** @jsxImportSource react */
import type { TableColumn } from '../../../index.ts'
import {
    Anchor,
    Cell,
    Document,
    Image,
    Keep,
    Link,
    Page,
    PageNumber,
    Row,
    Svg,
    Table,
    Text,
    TotalPages,
    View,
} from '../../../react.ts'
// --- shared body ---

interface Item {
    readonly name: string
    readonly quantity: number
    readonly cents: number
}

const items: readonly Item[] = Array.from({ length: 20 }, (_, index) => ({
    name: `Position ${index + 1}`,
    quantity: (index % 4) + 1,
    cents: 1250 * (index + 1),
}))

const euro = { minorUnits: 2, decimal: ',', group: '.', suffix: ' €' }

const columns = [
    { key: 'name', header: 'Item', width: '1fr' },
    { key: 'quantity', header: 'Qty', width: '15mm', align: 'right' },
    {
        key: 'cents',
        header: 'Amount',
        width: '30mm',
        align: 'right',
        sum: true,
        format: euro,
    },
] satisfies TableColumn<Item>[]

const supplier = [
    'Example Supplier GmbH',
    'Musterstraße 1',
    '12345 Musterstadt',
]
const customer = ['Musterkunde AG', 'Beispielweg 23', '54321 Beispielstadt']

const seal =
    '<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40" viewBox="0 0 40 40"><circle cx="20" cy="20" r="18" fill="none" stroke="#0f766e" stroke-width="3"/></svg>'

function Address({ lines }: { lines: readonly string[] }) {
    return (
        <View className="text-sm">
            {lines.map((line) => (
                <Text key={line}>{line}</Text>
            ))}
        </View>
    )
}

export function Invoice({ logo }: { logo: Uint8Array }) {
    const net = items.reduce((sum, item) => sum + item.cents, 0)
    return (
        <Document
            title="Invoice 2026-0815"
            lang="de-DE"
            author="Example Supplier GmbH"
            creationDate="2026-12-01"
        >
            <Page
                size="A4"
                className="px-[20mm] py-[15mm] text-[10pt]"
                header={
                    <Text className="text-xs text-gray-500">
                        Invoice 2026-0815, continued
                    </Text>
                }
                footer={
                    <Text className="text-xs text-right text-gray-500">
                        Page <PageNumber /> of <TotalPages />
                    </Text>
                }
                first={{ header: null }}
            >
                <View className="flex flex-row items-start justify-between mb-8">
                    <Image
                        src={logo}
                        alt="Example Supplier GmbH logo"
                        className="w-[40mm]"
                    />
                    <Svg src={seal} alt="Seal" className="w-[15mm]" />
                </View>
                <View className="flex flex-row justify-between mb-6">
                    <Address lines={supplier} />
                    <Address lines={customer} />
                </View>
                <Text role="h1" className="text-2xl font-bold mb-4">
                    Invoice
                </Text>
                <Text className="text-sm">
                    No. {'2026-0815'}, {items.length} items
                </Text>
                <Table
                    data={items}
                    columns={columns}
                    repeatHeader
                    cellClassName="px-2 py-1"
                    headerClassName="font-bold border-b"
                    rowClassName="odd:bg-gray-50"
                    footer={{ label: 'Total', className: 'font-bold border-t' }}
                    className="text-sm my-6"
                />
                <Table
                    columns={[
                        { width: '1fr' },
                        { width: '30mm', align: 'right', format: euro },
                    ]}
                    cellClassName="px-2"
                >
                    <Row header className="font-bold">
                        <Cell>Summary</Cell>
                        <Cell>Amount</Cell>
                    </Row>
                    <Row>
                        <Cell>Net</Cell>
                        <Cell value={net} />
                    </Row>
                    <Row>
                        <Cell>VAT 19 %</Cell>
                        <Cell value={Math.round(net * 0.19)} />
                    </Row>
                    <Row footer>
                        <Cell colSpan={2} className="text-xs">
                            Page <PageNumber /> of this invoice
                        </Cell>
                    </Row>
                </Table>
                <Keep withNext>
                    <Text role="h2" className="font-bold mt-6">
                        Terms
                    </Text>
                </Keep>
                <Text id="terms" className="text-sm">
                    Payable within 14 days without deduction.
                </Text>
                <Link href="#terms">
                    <Text className="underline">See the terms</Text>
                </Link>
                <Link href="https://example.com">
                    <Text className="text-blue-700">example.com</Text>
                </Link>
                <Anchor id="end" bookmark="End" />
            </Page>
        </Document>
    )
}
