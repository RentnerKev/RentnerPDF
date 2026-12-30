import type { DocumentAttributes } from '../../components/Types/props.types.ts'
import type { Invoice, InvoiceProfile, InvoiceTotals } from './invoice.types.ts'

/**
 * An electronic invoice with its profile, for `eInvoice` of a `Document`.
 * The output validates the attached XML like `invoiceToXml()`: the basic
 * rules of the input, then the full rules of the XML, where the output
 * can load them. @experimental
 */
export interface EInvoiceOptions {
    readonly invoice: Invoice
    /** `'EN 16931'` by default, or `'XRECHNUNG'`. */
    readonly profile?: InvoiceProfile
}

/** Styling of a visible invoice component. @experimental */
export interface InvoiceComponentProps {
    readonly className?: string
}

/** Styling of the table of `InvoiceLines` or `InvoiceTotals`. @experimental */
export interface InvoiceTableProps extends InvoiceComponentProps {
    /**
     * Classes every cell gets before its own, for example `px-2 py-1`.
     * Defaults to `px-1`, which keeps the columns apart.
     */
    readonly cellClassName?: string
}

/** Styling and rows of the table of `InvoiceTotals`. @experimental */
export interface InvoiceTotalsProps extends InvoiceTableProps {
    /**
     * Shows every total. By default, a total that only repeats the row before
     * it is left out: the total excluding VAT without charges and
     * allowances, the total VAT with one VAT rate and the total including
     * VAT without a prepaid amount. The amount due is always there.
     */
    readonly allRows?: boolean
}

/** Selects the party whose name and address to show. @experimental */
export interface InvoicePartyProps extends InvoiceComponentProps {
    /** `delivery` renders nothing on an invoice without a `delivery`. */
    readonly party: 'seller' | 'buyer' | 'delivery'
    /** `false` leaves out the first line, such as "Seller". */
    readonly heading?: boolean
}

/** Styling of the payment details and how to show the account. @experimental */
export interface InvoicePaymentTermsProps extends InvoiceComponentProps {
    /**
     * Shows the account of the buyer in full. By default, a direct debit shows
     * only its first and last characters, because an invoice passes through
     * many hands. The XML always has the full account.
     */
    readonly fullDebitedIban?: boolean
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
export interface InvoiceModelPresentation {
    readonly invoice: Invoice
    readonly locale: string
}

/**
 * What the invoice components show of an invoice XML: its values formatted
 * in the document's language, as `renderXmlInvoice()` maps them.
 */
export interface InvoiceRows {
    readonly seller: readonly string[]
    readonly buyer: readonly string[]
    readonly lines: readonly InvoiceLineRow[]
    readonly totals: readonly InvoiceTotalRow[]
    readonly payment: readonly string[]
    readonly notes: readonly string[]
    readonly amounts: Readonly<Partial<Record<keyof InvoiceTotals, string>>>
    readonly dates: Readonly<
        Partial<Record<NonNullable<InvoiceDateProps['field']>, string>>
    >
}

/** The rows of an invoice XML, with the document's display language. */
export interface InvoiceRowsPresentation {
    readonly rows: InvoiceRows
    readonly locale: string
}

/** What the invoice components of a document show. */
export type InvoicePresentation =
    InvoiceModelPresentation | InvoiceRowsPresentation

export interface PreparedInvoiceDocument {
    readonly attributes: DocumentAttributes
    readonly presentation: InvoiceModelPresentation
    /**
     * The full validation of the attached XML that an asynchronous output
     * waits for: it runs on the engine's threads or its module loads.
     * Rejects with `INVOICE_INVALID`.
     */
    readonly validation?: Promise<void> | undefined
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
