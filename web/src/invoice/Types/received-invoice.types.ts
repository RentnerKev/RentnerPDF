import type { XmlInvoiceProfile } from './xml-invoice.types.ts'

// The fields have the names that createInvoice() gives them. What a received
// invoice lacks is undefined, and a group that every invoice has is always
// there, so that reading a field needs no check of its group.

/** A postal address of a received invoice. */
export interface ReceivedInvoiceAddress {
    readonly line1: string | undefined
    readonly line2: string | undefined
    readonly line3: string | undefined
    readonly city: string | undefined
    readonly postalCode: string | undefined
    readonly countryCode: string | undefined
}

/** An identifier with the code of its scheme, such as `'0160'` for a GTIN. */
export interface ReceivedInvoiceId {
    readonly id: string
    readonly scheme: string | undefined
}

/** The contact of a party. */
export interface ReceivedInvoiceContact {
    readonly name: string | undefined
    readonly telephone: string | undefined
    readonly email: string | undefined
}

/** The seller, the buyer or the payee of a received invoice. */
export interface ReceivedInvoiceParty {
    /** The first identifier, separate from the legal, tax and electronic ones. */
    readonly id: string | undefined
    readonly name: string | undefined
    readonly address: ReceivedInvoiceAddress
    readonly vatId: string | undefined
    readonly taxRegistrationId: string | undefined
    readonly legalRegistrationId: string | undefined
    readonly electronicAddress: ReceivedInvoiceId | undefined
    readonly contact: ReceivedInvoiceContact | undefined
}

/** The VAT of a line, an allowance or a charge. */
export interface ReceivedInvoiceTax {
    /** The code of the category, such as `'S'` for the standard rate. */
    readonly category: string | undefined
    /** VAT percentage, for example `'19'`. */
    readonly rate: string | undefined
}

/** The VAT of a part of the breakdown, which says why there is none. */
export interface ReceivedInvoiceTotalTax extends ReceivedInvoiceTax {
    readonly exemptionReason: string | undefined
    readonly exemptionReasonCode: string | undefined
}

/** A period with a start, an end or both. */
export interface ReceivedInvoicePeriod {
    readonly start: string | undefined
    readonly end: string | undefined
}

/** An allowance or a charge of one line. */
export interface ReceivedInvoiceLineAllowance {
    readonly amount: string | undefined
    readonly percentage: string | undefined
    readonly baseAmount: string | undefined
    readonly reason: string | undefined
    readonly reasonCode: string | undefined
}

/** An allowance or a charge of the whole invoice. */
export interface ReceivedInvoiceAllowance extends ReceivedInvoiceLineAllowance {
    readonly tax: ReceivedInvoiceTax
}

/** A line of a received invoice. */
export interface ReceivedInvoiceLine {
    readonly id: string | undefined
    readonly name: string | undefined
    readonly description: string | undefined
    readonly sellerItemId: string | undefined
    readonly buyerItemId: string | undefined
    readonly standardId: ReceivedInvoiceId | undefined
    readonly period: ReceivedInvoicePeriod | undefined
    readonly quantity: string | undefined
    readonly unitCode: string | undefined
    /** The net price of one unit, or of `priceBaseQuantity` units. */
    readonly unitPrice: string | undefined
    /** For how many units `unitPrice` is, such as `'100'`, if not for one. */
    readonly priceBaseQuantity: string | undefined
    readonly charges: readonly ReceivedInvoiceLineAllowance[]
    readonly allowances: readonly ReceivedInvoiceLineAllowance[]
    readonly netAmount: string | undefined
    readonly tax: ReceivedInvoiceTax
}

/** An invoice that a received one corrects, credits or settles. */
export interface ReceivedInvoicePrecedingInvoice {
    readonly number: string | undefined
    readonly issueDate: string | undefined
}

/** Where the goods or services went, if the invoice says so. */
export interface ReceivedInvoiceDelivery {
    readonly partyName: string | undefined
    readonly address: ReceivedInvoiceAddress
}

/**
 * How the invoice is paid. An invoice can name several accounts: this is the
 * first one, and `xmlInvoice.payment.means` has all of them.
 */
export interface ReceivedInvoicePayment {
    /** The code of the means, such as `'58'` for a SEPA credit transfer. */
    readonly meansCode: string | undefined
    readonly iban: string | undefined
    readonly accountName: string | undefined
    readonly bic: string | undefined
    readonly reference: string | undefined
    readonly mandateReference: string | undefined
    readonly creditorId: string | undefined
    readonly debitedIban: string | undefined
}

/** The part of the total VAT that one category and rate have. */
export interface ReceivedInvoiceTaxSubtotal {
    readonly tax: ReceivedInvoiceTotalTax
    readonly taxableAmount: string | undefined
    readonly taxAmount: string | undefined
}

/** The totals that a received invoice states. */
export interface ReceivedInvoiceTotals {
    readonly lineNetAmount: string | undefined
    readonly allowanceTotal: string | undefined
    readonly chargeTotal: string | undefined
    readonly taxExclusive: string | undefined
    readonly taxTotal: string | undefined
    readonly taxInclusive: string | undefined
    readonly prepaidAmount: string | undefined
    readonly roundingAmount: string | undefined
    /** The amount due. */
    readonly payableAmount: string | undefined
}

/**
 * The data of a received invoice as `openInvoice()` gives it, with the names
 * of the fields of `createInvoice()`.
 *
 * Every value is the text of the XML: amounts such as `'838.95'` and dates
 * such as `'2026-12-30'`, neither checked nor calculated. A value that is
 * missing or empty is `undefined`; `validate()` says what is missing or
 * wrong. A minor release can add fields.
 */
export interface ReceivedInvoice {
    readonly number: string | undefined
    readonly issueDate: string | undefined
    readonly dueDate: string | undefined
    readonly deliveryDate: string | undefined
    readonly delivery: ReceivedInvoiceDelivery | undefined
    readonly invoicingPeriod: ReceivedInvoicePeriod | undefined
    readonly currency: string | undefined
    /**
     * What the invoice is, from its `typeCode`: `'invoice'` also for codes
     * such as those of partial and self-billed invoices. The amounts of a
     * credit note are positive, too.
     */
    readonly type: 'invoice' | 'credit-note' | 'corrected-invoice' | undefined
    /** The code of UNTDID 1001, such as `'380'` for an invoice. */
    readonly typeCode: string | undefined
    /** `undefined` for a specification that the reader does not know. */
    readonly profile: XmlInvoiceProfile | undefined
    readonly precedingInvoices: readonly ReceivedInvoicePrecedingInvoice[]
    readonly seller: ReceivedInvoiceParty
    readonly buyer: ReceivedInvoiceParty
    /** Who gets the money, if not the seller. */
    readonly payee: ReceivedInvoiceParty | undefined
    readonly buyerReference: string | undefined
    readonly purchaseOrderReference: string | undefined
    readonly salesOrderReference: string | undefined
    readonly contractReference: string | undefined
    readonly projectReference: string | undefined
    readonly despatchAdviceReference: string | undefined
    readonly lines: readonly ReceivedInvoiceLine[]
    readonly charges: readonly ReceivedInvoiceAllowance[]
    readonly allowances: readonly ReceivedInvoiceAllowance[]
    readonly payment: ReceivedInvoicePayment | undefined
    readonly paymentTerms: string | undefined
    readonly notes: readonly string[]
    readonly taxBreakdown: readonly ReceivedInvoiceTaxSubtotal[]
    readonly totals: ReceivedInvoiceTotals
}
