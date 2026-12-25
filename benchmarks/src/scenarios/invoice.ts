import { invoiceView, sampleItems } from '../lib/invoice.ts'
import { reportPageLabel } from '../lib/text-report.ts'
import type { InvoiceData, InvoiceScenario } from './Types/scenario.types.ts'

// Placeholder parties only; no real personal or company data.
export const sampleInvoice: InvoiceData = {
    number: 'RE-2026-0001',
    date: '30.11.2026',
    customerNumber: 'K-10042',
    supplier: {
        name: 'Sample Supplier GmbH',
        street: 'Example Street 1',
        city: '12345 Sample City',
        country: 'Germany',
        bankLine:
            'Sample Bank · IBAN DE00 0000 0000 0000 0000 00 · BIC SAMPDEXXXXX',
    },
    customer: {
        name: 'Customer Company AG',
        street: 'Placeholder Road 42',
        city: '54321 Demo Town',
        country: 'Germany',
    },
    items: sampleItems(20),
    vatRatePercent: 19,
}

/** The S2 scenario for `invoice`; S8 renders batches of distinct invoices. */
export const invoiceScenarioOf = (invoice: InvoiceData): InvoiceScenario => {
    const view = invoiceView(invoice)
    return {
        id: 's2',
        kind: 'invoice',
        title: 'One-page invoice (logo, address block, 20-row table, footer with "Page x of y")',
        pages: 1,
        invoice,
        view,
        expectedText: [
            view.title,
            invoice.customer.name,
            view.rows[0]?.[1] ?? '',
            view.rows.at(-1)?.[1] ?? '',
            view.totals.at(-1)?.[1] ?? '',
        ],
        allText: [
            view.title,
            view.senderLine,
            ...view.supplierLines,
            ...view.recipientLines,
            ...view.meta.flat(),
            ...view.columns.map((column) => column.header),
            ...view.rows.flat(),
            ...view.totals.flat(),
            view.footerLine,
            reportPageLabel(1, 1),
        ],
    }
}

export const invoiceScenario: InvoiceScenario = invoiceScenarioOf(sampleInvoice)
