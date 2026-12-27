/** @jsxImportSource react */
// `src/pdf/invoice.tsx` of the TanStack Start recipe.

// #region document
import type { TableColumn } from '@rentnerkev/pdf'
import {
    Document,
    Footer,
    Page,
    PageNumber,
    Svg,
    Table,
    Text,
    TotalPages,
    View,
} from '@rentnerkev/pdf/react'
import { use } from 'react'
import { cn } from '../lib/cn.ts'
import type { Invoice, InvoiceItem } from './invoice-data.ts'
import logo from './logo.svg?raw'

const euro = { minorUnits: 2, decimal: ',', group: '.', suffix: ' €' }

const columns = [
    { key: 'position', header: 'Pos.', width: '12mm' },
    { key: 'description', header: 'Beschreibung', width: '1fr' },
    {
        key: 'amountCents',
        header: 'Gesamt',
        width: '28mm',
        align: 'right',
        format: euro,
        sum: true,
    },
] satisfies TableColumn<InvoiceItem>[]

export function InvoiceDocument({ invoice }: { invoice: Promise<Invoice> }) {
    const data = use(invoice)
    return (
        <Document title={`Rechnung ${data.number}`} lang="de-DE">
            <Page
                size="A4"
                className="pt-[45mm] pr-[20mm] pb-[12mm] pl-[25mm] text-[10pt] text-ink"
            >
                <View className="absolute top-[15mm] right-[20mm] left-[25mm] flex flex-row items-center gap-3 border-b-2 border-brand pb-2">
                    <Svg src={logo} alt="Logo" className="size-[10mm]" />
                    <Text className="text-2xl font-bold text-brand">
                        Beispiel GmbH
                    </Text>
                </View>
                <View className="h-[45mm] w-[85mm]">
                    <Text>{data.recipient.join('\n')}</Text>
                </View>
                <Text
                    role="h1"
                    className={cn('font-bold', data.overdue && 'text-red-700')}
                >
                    Rechnung {data.number}
                </Text>
                <Table
                    data={data.items}
                    columns={columns}
                    className="mt-[4.23mm] text-[9pt]"
                    headerClassName="border-b border-brand font-bold"
                    rowClassName="odd:bg-gray-50"
                    runningTotals={{
                        carryForwardLabel: 'Übertrag',
                        broughtForwardLabel: 'Übertrag',
                    }}
                    totals={{ label: 'Nettobetrag' }}
                />
                <Footer className="text-right text-[7pt] text-gray-600">
                    <Text>
                        Seite <PageNumber /> von <TotalPages />
                    </Text>
                </Footer>
            </Page>
        </Document>
    )
}
// #endregion document
