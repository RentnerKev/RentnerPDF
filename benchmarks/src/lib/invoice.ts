import type { InvoiceView } from '../scenarios/Types/invoice-view.types.ts'
import type {
    InvoiceData,
    InvoiceItem,
} from '../scenarios/Types/scenario.types.ts'

const money = new Intl.NumberFormat('de-DE', {
    style: 'currency',
    currency: 'EUR',
})

/** Formats integer minor units (cents) the same way for every adapter. */
function formatCents(cents: number): string {
    return money.format(cents / 100)
}

function lineTotalCents(item: InvoiceItem): number {
    return item.quantity * item.unitPriceCents
}

interface InvoiceTotals {
    readonly netCents: number
    readonly vatCents: number
    readonly grossCents: number
}

function invoiceTotals(invoice: InvoiceData): InvoiceTotals {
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

export function invoiceView(invoice: InvoiceData): InvoiceView {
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

/**
 * Deterministic invoice lines: same input, same document, every run.
 * `variant` shifts services, quantities and prices for the distinct
 * invoices of a batch (S8); variant 0 is the S2 invoice.
 */
export function sampleItems(count: number, variant = 0): InvoiceItem[] {
    return Array.from({ length: count }, (_, index) => {
        const shifted = index + variant
        return {
            position: index + 1,
            description: `${services[shifted % services.length]} (item ${index + 1})`,
            quantity: (shifted % 4) + 1,
            unitPriceCents: 4_500 + ((shifted * 1_237) % 9_000),
        }
    })
}
