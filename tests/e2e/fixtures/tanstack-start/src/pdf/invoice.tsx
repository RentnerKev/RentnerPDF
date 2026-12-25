// A DIN 5008 invoice letter with the React components: logo, address
// field, a data table with running totals and a totals row, and
// "Seite x von y" in the footer of every page.
import type { TableColumn } from '@rentnerkev/pdf'
import {
    Document,
    Page,
    PageNumber,
    Svg,
    Table,
    Text,
    TotalPages,
    View,
} from '@rentnerkev/pdf/react'
import { createContext, use, useContext } from 'react'
import { cn } from '../lib/cn.ts'
import type { Invoice, InvoiceItem } from './invoice-data.ts'
import logo from './logo.svg?raw'

const euro = { minorUnits: 2, decimal: ',', group: '.', suffix: ' €' }

const columns = [
    { key: 'position', header: 'Pos.', width: '12mm' },
    { key: 'description', header: 'Beschreibung', width: '1fr' },
    { key: 'quantity', header: 'Menge', width: '16mm', align: 'right' },
    {
        key: 'unitCents',
        header: 'Einzelpreis',
        width: '26mm',
        align: 'right',
        format: euro,
    },
    {
        key: 'amountCents',
        header: 'Gesamt',
        width: '28mm',
        align: 'right',
        format: euro,
        sum: true,
    },
] satisfies TableColumn<InvoiceItem>[]

const Sender = createContext(
    'Beispiel GmbH · Musterstraße 1 · 12345 Musterstadt',
)

function formatCents(cents: number): string {
    return `${(cents / 100).toLocaleString('de-DE', { minimumFractionDigits: 2 })} €`
}

function Footer() {
    return (
        <View className="flex flex-row justify-between border-t-[0.5pt] border-gray-400 pt-2 text-[7pt] text-gray-600">
            <Text>{useContext(Sender)}</Text>
            <Text>
                Seite <PageNumber /> von <TotalPages />
            </Text>
        </View>
    )
}

function Total({
    label,
    cents,
    strong = false,
}: {
    label: string
    cents: number
    strong?: boolean
}) {
    return (
        <View
            className={cn(
                'flex flex-row justify-between',
                strong && 'border-t border-brand pt-1 font-bold',
            )}
        >
            <Text>{label}</Text>
            <Text>{formatCents(cents)}</Text>
        </View>
    )
}

export function InvoiceDocument({ invoice }: { invoice: Promise<Invoice> }) {
    const data = use(invoice)
    const net = data.items.reduce((sum, item) => sum + item.amountCents, 0)
    const vat = Math.round(net * 0.19)
    return (
        <Document title={`Rechnung ${data.number}`} lang="de-DE">
            <Page
                size="A4"
                className="pt-[45mm] pr-[20mm] pb-[12mm] pl-[25mm] text-[10pt] text-ink"
                footer={<Footer />}
            >
                <View className="absolute top-[15mm] right-[20mm] left-[25mm] flex flex-row items-center gap-3 border-b-2 border-brand pb-2">
                    <Svg src={logo} alt="Logo" className="size-[10mm]" />
                    <Text className="text-2xl font-bold text-brand">
                        Beispiel GmbH
                    </Text>
                </View>
                <View className="h-[45mm] w-[85mm]">
                    <Text className="text-[7pt] text-gray-600">
                        {useContext(Sender)}
                    </Text>
                    <Text className="mt-2">{data.recipient.join('\n')}</Text>
                </View>
                <Text role="h1" className="font-bold">
                    Rechnung {data.number} vom {data.date}
                </Text>
                <Table
                    data={data.items}
                    columns={columns}
                    className="mt-[4.23mm] text-[9pt]"
                    cellClassName="px-1 py-[2pt]"
                    headerClassName="border-b border-brand font-bold"
                    rowClassName="odd:bg-brand-muted"
                    runningTotals={{
                        carryForwardLabel: 'Übertrag',
                        broughtForwardLabel: 'Übertrag',
                    }}
                    totals={{ label: 'Nettobetrag' }}
                />
                <View className="mt-3 ml-auto flex w-[70mm] flex-col gap-1 text-[9pt] break-inside-avoid">
                    <Total label="Umsatzsteuer 19 %" cents={vat} />
                    <Total label="Rechnungsbetrag" cents={net + vat} strong />
                </View>
            </Page>
        </Document>
    )
}
