/** @jsxImportSource @rentnerkev/pdf */
// The App Router invoice: the own JSX runtime with an async component that
// loads its data and context, as route handlers run on Next.js' server
// components React, where React hooks are not available.
import {
    createContext,
    Document,
    Page,
    PageNumber,
    Table,
    type TableColumn,
    Text,
    TotalPages,
    useContext,
} from '@rentnerkev/pdf'
import { type InvoiceItem, loadInvoice } from './invoice-data.ts'

const euro = { minorUnits: 2, decimal: ',', group: '.', suffix: ' €' }

const columns = [
    { key: 'position', header: 'Pos.', width: '12mm' },
    { key: 'description', header: 'Description', width: '1fr' },
    { key: 'quantity', header: 'Qty', width: '14mm', align: 'right' },
    {
        key: 'amountCents',
        header: 'Amount',
        width: '28mm',
        align: 'right',
        format: euro,
        sum: true,
    },
] satisfies TableColumn<InvoiceItem>[]

const Sender = createContext('Sample Company · 1 Example Road · Sample City')

function Footer() {
    return (
        <Text className="text-right text-[8pt]">
            {useContext(Sender)} · Page <PageNumber /> of <TotalPages />
        </Text>
    )
}

export async function Invoice({ number }: { number: string }) {
    const invoice = await loadInvoice(number)
    return (
        <Document title={`Invoice ${invoice.number}`} lang="en">
            <Page size="A4" className="p-[20mm] text-sm" footer={<Footer />}>
                <Text role="h1" className="mb-2 text-2xl font-bold">
                    Invoice {invoice.number}
                </Text>
                <Text className="mb-4">{invoice.recipient}</Text>
                <Table data={invoice.items} columns={columns} />
            </Page>
        </Document>
    )
}
