// The Pages Router report: React components with context and `use()`,
// rendered by `renderToPdf()` with the app's React.
import type { TableColumn } from '@rentnerkev/pdf'
import {
    Document,
    Page,
    PageNumber,
    Table,
    Text,
    TotalPages,
} from '@rentnerkev/pdf/react'
import { createContext, use, useContext } from 'react'
import type { Invoice, InvoiceItem } from './invoice-data.ts'

const columns = [
    { key: 'position', header: 'Pos.', width: '12mm' },
    { key: 'description', header: 'Description', width: '1fr' },
    {
        key: 'amountCents',
        header: 'Amount',
        width: '28mm',
        align: 'right',
        format: { minorUnits: 2, suffix: ' EUR' },
        sum: true,
    },
] satisfies TableColumn<InvoiceItem>[]

const Title = createContext('Report')

function Heading() {
    return (
        <Text role="h1" className="mb-4 text-2xl font-bold">
            {useContext(Title)}
        </Text>
    )
}

function Items({ invoice }: { invoice: Promise<Invoice> }) {
    return <Table data={use(invoice).items} columns={columns} />
}

export function ReportDocument({ invoice }: { invoice: Promise<Invoice> }) {
    return (
        <Title value="Service report">
            <Document title="Service report" lang="en">
                <Page
                    size="A4"
                    className="p-[20mm] text-sm"
                    footer={
                        <Text className="text-right text-[8pt]">
                            Page <PageNumber /> of <TotalPages />
                        </Text>
                    }
                >
                    <Heading />
                    <Items invoice={invoice} />
                </Page>
            </Document>
        </Title>
    )
}
