import type { DocumentAttributes } from '../../components/Types/props.ts'
import type { Invoice, InvoiceProfile, InvoiceTotals } from './invoice.ts'

/** Automatic attachment and metadata for a document's electronic invoice. @experimental */
export interface EInvoiceOptions {
    readonly invoice: Invoice
    readonly profile: InvoiceProfile
}

/** Styling of a visible invoice component. @experimental */
export interface InvoiceComponentProps {
    readonly className?: string
}

/** Selects the party whose name and address to show. @experimental */
export interface InvoicePartyProps extends InvoiceComponentProps {
    readonly party: 'seller' | 'buyer'
}

/** Selects the computed amount to show. @experimental */
export interface InvoiceAmountProps extends InvoiceComponentProps {
    /** Defaults to the amount payable. */
    readonly field?: keyof InvoiceTotals
}

/** Selects the invoice date to show. @experimental */
export interface InvoiceDateProps extends InvoiceComponentProps {
    /** Defaults to the issue date. An unset delivery date or due date renders nothing. */
    readonly field?: 'issueDate' | 'deliveryDate' | 'dueDate'
}

/** The same invoice that was serialized, with the document's display language. */
export interface InvoicePresentation {
    readonly invoice: Invoice
    readonly locale: string
}

export interface PreparedInvoiceDocument {
    readonly attributes: DocumentAttributes
    readonly presentation: InvoicePresentation
}

export interface InvoiceLineRow {
    readonly id: string
    readonly name: string
    readonly quantity: string
    readonly unitPrice: string
    readonly tax: string
    readonly netAmount: string
}

export interface InvoiceTotalRow {
    readonly label: string
    readonly amount: string
}
