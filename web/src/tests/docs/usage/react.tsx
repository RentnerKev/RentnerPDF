/** @jsxImportSource react */
// Snippets of docs/usage.md: the React path. Placeholder data only.
async function loadInvoice(id: string): Promise<InvoiceData> {
    return {
        number: id,
        items: [
            { name: 'Consulting', cents: 120_000 },
            { name: 'Travel expenses', cents: 14_550 },
        ],
    }
}

// #region render
import { createContext, use, useContext } from 'react'
import { createEngine, type TableColumn } from '@rentnerkev/pdf'
import {
    Document,
    Page,
    PageNumber,
    renderToPdf,
    Table,
    Text,
    TotalPages,
} from '@rentnerkev/pdf/react'

interface Item {
    readonly name: string
    readonly cents: number
}

interface InvoiceData {
    readonly number: string
    readonly items: readonly Item[]
}

const engine = await createEngine()
const Accent = createContext('text-teal-700')

const columns = [
    { key: 'name', header: 'Item', width: '1fr' },
    {
        key: 'cents',
        header: 'Amount',
        width: '30mm',
        align: 'right',
        sum: true,
        format: { minorUnits: 2, decimal: ',', group: '.', suffix: ' €' },
    },
] satisfies TableColumn<Item>[]

function Invoice({ invoice }: { invoice: Promise<InvoiceData> }) {
    const data = use(invoice) // renderToPdf waits for the data
    const accent = useContext(Accent)
    return (
        <Document title={`Invoice ${data.number}`} lang="en">
            <Page
                size="A4"
                className="p-page text-sm"
                footer={
                    <Text className="text-right text-xs">
                        Page <PageNumber /> of <TotalPages />
                    </Text>
                }
            >
                <Text role="h1" className={`mb-6 text-2xl ${accent}`}>
                    Invoice {data.number}
                </Text>
                <Table
                    data={data.items}
                    columns={columns}
                    cellClassName="px-2 py-1"
                    headerClassName="border-b font-bold"
                    totals={{ label: 'Total', className: 'font-bold' }}
                />
            </Page>
        </Document>
    )
}

// In a route handler or server function:
export async function invoiceResponse(id: string): Promise<Response> {
    const pdf = await renderToPdf(<Invoice invoice={loadInvoice(id)} />, {
        engine,
        timeoutMs: 10_000,
    })
    return new Response(pdf, {
        headers: { 'content-type': 'application/pdf' },
    })
}
// #endregion render
