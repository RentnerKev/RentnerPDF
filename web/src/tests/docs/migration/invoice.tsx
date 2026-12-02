/** @jsxImportSource react */
// The S2 invoice (benchmarks/) of docs/migrating-from-react-pdf.md, on the
// RentnerPDF side. The guide shows the React-PDF version next to it. All
// names, addresses and numbers are placeholders.
// #region data
interface Item {
    readonly position: number
    readonly description: string
    readonly quantity: number
    readonly unitPriceCents: number
}

interface Invoice {
    readonly number: string
    readonly date: string
    readonly customerNumber: string
    readonly supplier: readonly string[]
    readonly customer: readonly string[]
    readonly bank: string
    readonly items: readonly Item[]
    readonly vatPercent: number
}

const sampleInvoice: Invoice = {
    number: '2026-001',
    date: '01.12.2026',
    customerNumber: 'K-1001',
    supplier: ['Muster GmbH', 'Musterstraße 1', '12345 Musterstadt'],
    customer: [
        'Beispiel AG',
        'Erika Musterfrau',
        'Beispielweg 2',
        '54321 Beispielstadt',
    ],
    bank: 'Musterbank · IBAN DE00 0000 0000 0000 0000 00',
    items: Array.from({ length: 20 }, (_, index) => ({
        position: index + 1,
        description: `Service ${index + 1}`,
        quantity: (index % 4) + 1,
        unitPriceCents: 4_500 + ((index * 1_237) % 9_000),
    })),
    vatPercent: 19,
}
// #endregion data

// #region invoice
import { readFile } from 'node:fs/promises'
import { createEngine, type TableColumn } from '@rentnerkev/pdf'
import {
    Cell,
    Document,
    Image,
    Page,
    PageNumber,
    renderToPdf,
    Row,
    Table,
    Text,
    TotalPages,
    View,
} from '@rentnerkev/pdf/react'

const engine = await createEngine({
    fonts: [
        await readFile('fonts/Brand-Regular.ttf'),
        await readFile('fonts/Brand-Bold.ttf'),
    ],
})
const logo = await readFile('logo.png')

// Amounts stay integer cents; the engine writes them with the format.
const euro = { minorUnits: 2, decimal: ',', group: '.', suffix: ' €' }

type Line = Item & { readonly amountCents: number }
const columns = [
    { key: 'position', header: 'Pos', width: '1fr', align: 'right' },
    { key: 'description', header: 'Description', width: '8fr' },
    { key: 'quantity', header: 'Qty', width: '1.5fr', align: 'right' },
    {
        key: 'unitPriceCents',
        header: 'Unit price',
        width: '3fr',
        align: 'right',
        format: euro,
    },
    {
        key: 'amountCents',
        header: 'Amount',
        width: '3fr',
        align: 'right',
        format: euro,
    },
] satisfies TableColumn<Line>[]

function InvoiceDocument({ invoice }: { invoice: Invoice }) {
    const lines = invoice.items.map((item) => ({
        ...item,
        amountCents: item.quantity * item.unitPriceCents,
    }))
    const net = lines.reduce((sum, line) => sum + line.amountCents, 0)
    const vat = Math.round((net * invoice.vatPercent) / 100)
    return (
        <Document title={`Invoice ${invoice.number}`} lang="en">
            <Page
                size="A4"
                className="px-[57pt] pt-[42pt] pb-[28pt] text-[9pt] leading-[normal]"
                footer={
                    <View className="flex justify-between text-[7pt] text-gray-500">
                        <Text>{invoice.bank}</Text>
                        <Text>
                            Page <PageNumber /> of <TotalPages />
                        </Text>
                    </View>
                }
            >
                <View className="mb-[28pt] flex justify-between">
                    <Image src={logo} alt="Logo" className="w-[120pt]" />
                    <View className="text-right">
                        {invoice.supplier.map((line, index) => (
                            <Text
                                key={line}
                                className={index === 0 ? 'font-bold' : ''}
                            >
                                {line}
                            </Text>
                        ))}
                    </View>
                </View>
                <Text className="mb-[6pt] text-[7pt] text-gray-500">
                    {invoice.supplier.join(' · ')}
                </Text>
                <View className="mb-[24pt] flex justify-between">
                    <View>
                        {invoice.customer.map((line) => (
                            <Text key={line}>{line}</Text>
                        ))}
                    </View>
                    <View>
                        <Text>Invoice date: {invoice.date}</Text>
                        <Text>Customer no.: {invoice.customerNumber}</Text>
                    </View>
                </View>
                <Text role="h1" className="mb-[12pt] text-[16pt] font-bold">
                    Invoice {invoice.number}
                </Text>
                <Table
                    data={lines}
                    columns={columns}
                    cellClassName="px-[3pt] py-[3pt]"
                    headerClassName="border-b border-gray-900 font-bold"
                    rowClassName="even:bg-gray-100"
                />
                <Table
                    columns={[
                        { width: '1fr' },
                        { align: 'right', format: euro },
                    ]}
                    cellClassName="py-[2pt]"
                    className="mt-[10pt] ml-auto w-[200pt]"
                >
                    <Row>
                        <Cell>Net</Cell>
                        <Cell value={net} />
                    </Row>
                    <Row>
                        <Cell>VAT {invoice.vatPercent} %</Cell>
                        <Cell value={vat} />
                    </Row>
                    <Row className="font-bold">
                        <Cell>Total</Cell>
                        <Cell value={net + vat} />
                    </Row>
                </Table>
            </Page>
        </Document>
    )
}

const pdf = await renderToPdf(<InvoiceDocument invoice={sampleInvoice} />, {
    engine,
})
// #endregion invoice

export { engine, InvoiceDocument, pdf, sampleInvoice, type Invoice, type Item }
