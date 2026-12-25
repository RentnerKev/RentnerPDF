import type { Invoice, InvoiceProfile } from './invoice.types.ts'
import type { XmlInvoiceThreadValidator } from './xml-invoice-reader.types.ts'
import type { XmlInvoiceFinding } from './xml-invoice-validation.types.ts'

/** XML that RentnerPDF wrote for an invoice, before an output returns it. */
export interface GeneratedInvoiceXml {
    readonly invoice: Invoice
    readonly profile: InvoiceProfile
    readonly syntax: 'cii' | 'ubl'
    readonly xml: string
}

/** How an output checks the XML it wrote with the full rules. */
export interface InvoiceXmlCheck {
    /** A synchronous output checks at once and cannot wait. */
    readonly sync: boolean
    /** The validation on the threads of the output's engine, if it has any. */
    readonly validate?: XmlInvoiceThreadValidator | undefined
    /**
     * Aborts with the output, which then no longer waits for `validate`;
     * without it, the output waits to the end.
     */
    readonly signal?: AbortSignal | undefined
}

/** The findings once a validation has run; undefined if none could load. */
export type PendingFindings = Promise<readonly XmlInvoiceFinding[] | undefined>
