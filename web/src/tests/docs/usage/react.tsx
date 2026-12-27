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
import { createEngine, numberFormat, type TableColumn } from '@rentnerkev/pdf'
import {
    Document,
    Footer,
    Page,
    PageNumber,
    pdfResponse,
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
        format: numberFormat('de-DE', 'EUR'),
    },
] satisfies TableColumn<Item>[]

function Invoice({ invoice }: { invoice: Promise<InvoiceData> }) {
    const data = use(invoice) // the render waits for the data
    const accent = useContext(Accent)
    return (
        <Document title={`Invoice ${data.number}`} lang="en">
            <Page size="A4" className="p-page text-sm">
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
                <Footer className="mt-[6mm] text-right text-xs">
                    <Text>
                        Page <PageNumber /> of <TotalPages />
                    </Text>
                </Footer>
            </Page>
        </Document>
    )
}

// In a route handler or server function:
export async function answer(request: Request, id: string): Promise<Response> {
    return pdfResponse(request, <Invoice invoice={loadInvoice(id)} />, {
        engine,
        filename: `${id}.pdf`,
        timeoutMs: 10_000,
    })
}
// #endregion render
