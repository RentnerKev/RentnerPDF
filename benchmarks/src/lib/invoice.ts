import type { InvoiceView } from '../scenarios/Types/invoice-view.ts'
import type { InvoiceData, InvoiceItem } from '../scenarios/Types/scenario.ts'

const money = new Intl.NumberFormat('de-DE', {
    style: 'currency',
    currency: 'EUR',
})

/** Formats integer minor units (cents) the same way for every adapter. */
export const formatCents = (cents: number): string => money.format(cents / 100)

export const lineTotalCents = (item: InvoiceItem): number =>
    item.quantity * item.unitPriceCents

export interface InvoiceTotals {
    readonly netCents: number
    readonly vatCents: number
    readonly grossCents: number
}

export const invoiceTotals = (invoice: InvoiceData): InvoiceTotals => {
    const netCents = invoice.items.reduce(
        (sum, item) => sum + lineTotalCents(item),
        0,
    )
    const vatCents = Math.round((netCents * invoice.vatRatePercent) / 100)
    return { netCents, vatCents, grossCents: netCents + vatCents }
}

const services = [
    'Consulting, on site',
    'Network installation',
    'Firewall configuration',
    'Server maintenance',
    'Backup verification',
    'Workstation setup',
    'Licence renewal',
    'Remote support',
] as const

export const pageLabel = (page: number, total: number): string =>
    `Page ${page} of ${total}`

export const invoiceView = (invoice: InvoiceData): InvoiceView => {
    const { supplier, customer } = invoice
    const totals = invoiceTotals(invoice)
    return {
        title: `Invoice ${invoice.number}`,
        senderLine: `${supplier.name} · ${supplier.street} · ${supplier.city}`,
        supplierLines: [supplier.name, supplier.street, supplier.city],
        recipientLines: [
            customer.name,
            customer.street,
            customer.city,
            customer.country,
        ],
        meta: [
            ['Invoice date', invoice.date],
            ['Customer no.', invoice.customerNumber],
        ],
        columns: [
            { header: 'Pos', align: 'right', weight: 1 },
            { header: 'Description', align: 'left', weight: 8 },
            { header: 'Qty', align: 'right', weight: 1.5 },
            { header: 'Unit price', align: 'right', weight: 3 },
            { header: 'Amount', align: 'right', weight: 3 },
        ],
        rows: invoice.items.map((item) => [
            String(item.position),
            item.description,
            String(item.quantity),
            formatCents(item.unitPriceCents),
            formatCents(lineTotalCents(item)),
        ]),
        totals: [
            ['Net', formatCents(totals.netCents)],
            [`VAT ${invoice.vatRatePercent} %`, formatCents(totals.vatCents)],
            ['Total', formatCents(totals.grossCents)],
        ],
        footerLine: supplier.bankLine,
    }
}

/** Deterministic invoice lines: same input, same document, every run. */
export const sampleItems = (count: number): InvoiceItem[] =>
    Array.from({ length: count }, (_, index) => ({
        position: index + 1,
        description: `${services[index % services.length]} (item ${index + 1})`,
        quantity: (index % 4) + 1,
        unitPriceCents: 4_500 + ((index * 1_237) % 9_000),
    }))
