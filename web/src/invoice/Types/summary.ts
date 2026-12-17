import type { InvoicePartyInput, InvoiceTotals } from './invoice.ts'

/** A trade party as far as the profile of the invoice describes it. */
export type InvoiceSummaryParty = Partial<
    Pick<InvoicePartyInput, 'name' | 'vatId' | 'taxRegistrationId'>
> & { readonly address: Partial<InvoicePartyInput['address']> }

/** Values of an invoice as its XML has them. Absent ones are left out. */
export interface InvoiceSummary {
    /** The name of a known profile, otherwise its identifier. */
    readonly profile?: string
    readonly number?: string
    /** Code of the document type, for example '380' for an invoice. */
    readonly typeCode?: string
    /** Calendar date in YYYY-MM-DD format. */
    readonly issueDate?: string
    readonly currency?: string
    readonly seller: InvoiceSummaryParty
    readonly buyer: InvoiceSummaryParty
    readonly totals: Partial<
        Pick<
            InvoiceTotals,
            'taxExclusive' | 'taxTotal' | 'taxInclusive' | 'payableAmount'
        >
    > & { readonly prepaid?: string }
}

export type InvoiceReading =
    | { readonly status: 'ready'; readonly summary: InvoiceSummary }
    /** XML of another kind or version, for example ZUGFeRD 1.0. */
    | { readonly status: 'unsupported' }
    /** No well-formed XML. */
    | { readonly status: 'unreadable' }
