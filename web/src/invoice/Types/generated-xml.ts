import type { Invoice, InvoiceProfile } from './invoice.ts'

/** XML that RentnerPDF wrote for an invoice, before an output returns it. */
export interface GeneratedInvoiceXml {
    readonly invoice: Invoice
    readonly profile: InvoiceProfile
    readonly syntax: 'cii' | 'ubl'
    readonly xml: string
}
