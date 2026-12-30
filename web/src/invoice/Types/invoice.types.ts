import type { DocumentAttributes } from '../../components/Types/props.types.ts'
import type { invoiceDocument } from '../document-symbol.ts'
import type { InvoiceXmlCheck } from './generated-xml.types.ts'
import type { PreparedInvoiceDocument } from './presentation.types.ts'
import type { InvoiceUnit, InvoiceUnitCode } from './unit-code.types.ts'

/** @experimental Profile selected when the invoice is written. */
export type InvoiceProfile = 'EN 16931' | 'XRECHNUNG'

/** @experimental XML syntax and profile. */
export type InvoiceXmlFormat = 'factur-x' | 'xrechnung-cii' | 'xrechnung-ubl'

/** @experimental */
export interface InvoiceXmlOptions {
    readonly format: InvoiceXmlFormat
}

/** @experimental */
export interface InvoiceValidationOptions {
    readonly profile: InvoiceProfile
}

/** @experimental Where `loadInvoiceValidation()` loads the validation. */
export interface InvoiceValidationLoadOptions {
    /**
     * Browsers: the URL of a directory with a copy of the package's
     * `dist/wasm/pkg/`, such as `'/rentnerpdf/'`, which holds
     * `rentnerpdf_invoice.wasm`, as for `readXmlInvoice()`. A relative URL
     * resolves against the page. Node.js and Bun validate with the native
     * addon when it is installed.
     */
    readonly assetBaseUrl?: string | URL
}

/** @experimental */
export interface InvoiceIssue {
    readonly rule: string
    readonly path: string
    readonly message: string
}

/**
 * @experimental Credit notes use positive quantities and amounts. A corrected
 * invoice takes the place of one that was already sent: it contains all lines
 * with their right values, not the difference.
 */
export type InvoiceType = 'invoice' | 'credit-note' | 'corrected-invoice'

/** @experimental An invoice that another one corrects, credits or settles. */
export interface InvoicePrecedingInvoice {
    readonly number: string
    /** Calendar date in YYYY-MM-DD format. */
    readonly issueDate?: string
}

/**
 * @experimental The VAT category: standard rate (`S`), zero rate (`Z`),
 * exempt (`E`), reverse charge (`AE`), intra-community supply (`K`), export
 * outside the EU (`G`) or outside the scope of VAT (`O`). All but `S` have a
 * rate of 0.
 */
export type InvoiceTaxCategory = 'S' | 'Z' | 'E' | 'AE' | 'K' | 'G' | 'O'

/**
 * @experimental The VAT categories without VAT as words: `zero-rated` (`Z`),
 * `exempt` (`E`), `reverse-charge` (`AE`), `intra-community-supply` (`K`),
 * `export` (`G`) for one outside the EU, and `outside-scope` (`O`). A tax
 * adviser knows which of them applies.
 */
export type InvoiceTaxName =
    | 'zero-rated'
    | 'exempt'
    | 'reverse-charge'
    | 'intra-community-supply'
    | 'export'
    | 'outside-scope'

/**
 * @experimental A decimal as a string or a number. A number counts with its
 * shortest decimal form, so `85.1` is exactly 85.1. One with more than 15
 * significant digits, such as `0.1 + 0.2`, fails.
 */
export type InvoiceDecimalInput = string | number

/**
 * @experimental The VAT in one word: a number is the rate in percent, such as
 * 19, and a name is a case without VAT, such as `'reverse-charge'`.
 */
export type InvoiceTaxShorthand = number | InvoiceTaxName

/** @experimental The VAT with its details, for example why none is charged. */
export interface InvoiceTaxInput {
    /** The category as a word, or its code. */
    readonly category: InvoiceTaxCategory | InvoiceTaxName
    /**
     * VAT percentage, for example 19 or '7.5'. The category `S` needs one, for
     * all others it is 0.
     */
    readonly rate?: InvoiceDecimalInput
    /** Why no VAT is charged. `exempt` needs a reason or its code. */
    readonly exemptionReason?: string
    /**
     * A code of the VATEX list. `AE`, `K`, `G` and `O` have one code each,
     * which is set by default.
     */
    readonly exemptionReasonCode?: string
}

/** @experimental */
export interface InvoiceTax extends InvoiceTaxInput {
    readonly category: InvoiceTaxCategory
    /** VAT percentage as a decimal string, for example '19' or '7.5'. */
    readonly rate: string
}

/** @experimental */
export interface InvoiceAddress {
    readonly line1?: string
    readonly line2?: string
    readonly city: string
    readonly postalCode: string
    readonly countryCode: string
}

/** @experimental */
export interface InvoiceElectronicAddress {
    readonly id: string
    /** Electronic Address Scheme code, for example 'EM' for email. */
    readonly scheme: string
}

/** @experimental A period with a start, an end or both. */
export interface InvoicePeriod {
    /** First day in YYYY-MM-DD format. */
    readonly start?: string
    /** Last day in YYYY-MM-DD format. */
    readonly end?: string
}

/** @experimental Where the goods or services go, if not to the buyer's address. */
export interface InvoiceDelivery {
    /** Defaults to the buyer. */
    readonly partyName?: string
    readonly address: InvoiceAddress
}

/** @experimental A registered number of an item, such as its GTIN. */
export interface InvoiceStandardId {
    readonly id: string
    /** Code of the list ISO 6523 ICD: '0160' for a GTIN. */
    readonly scheme: string
}

/** @experimental */
export interface InvoiceContact {
    readonly name: string
    readonly telephone: string
    readonly email: string
}

/** @experimental */
export interface InvoicePartyInput {
    /** Party identifier, separate from the legal, tax and electronic identifiers. */
    readonly id?: string
    readonly name: string
    readonly address: InvoiceAddress
    readonly vatId?: string
    readonly taxRegistrationId?: string
    readonly legalRegistrationId?: string
    readonly electronicAddress?: InvoiceElectronicAddress
    readonly contact?: InvoiceContact
}

/** @experimental */
export interface InvoiceLineInput {
    /** Defaults to the one-based line number. */
    readonly id?: string
    readonly name: string
    readonly description?: string
    /** The article number of the seller. */
    readonly sellerItemId?: string
    /** The article number of the buyer. */
    readonly buyerItemId?: string
    /** For example `{ id: '04012345123456', scheme: '0160' }` for a GTIN. */
    readonly standardId?: InvoiceStandardId
    /** The time that this line covers, if not that of the invoice. */
    readonly period?: InvoicePeriod
    readonly quantity: InvoiceDecimalInput
    /**
     * What the quantity counts, for example `'hour'`, `'piece'` or `'kg'`.
     * Without it and a `unitCode`, the line counts in units of one.
     */
    readonly unit?: InvoiceUnit
    /**
     * The UN/ECE code of a unit that has no name in `unit`, for example 'NAR'
     * for the number of articles.
     */
    readonly unitCode?: InvoiceUnitCode
    /** Net price per unit. */
    readonly unitPrice: InvoiceDecimalInput
    /** What this line costs more, such as a surcharge for express delivery. */
    readonly charges?: readonly InvoiceLineChargeInput[]
    /** What this line costs less, such as a discount of 10 percent. */
    readonly allowances?: readonly InvoiceLineAllowanceInput[]
    /** Defaults to the `tax` of the invoice. */
    readonly tax?: InvoiceTaxShorthand | InvoiceTaxInput
}

/**
 * @experimental An allowance of one line, with either an `amount` or a
 * `percentage`. All of them together cannot exceed the amount of the line.
 */
export interface InvoiceLineAllowanceInput {
    /** Net amount. */
    readonly amount?: InvoiceDecimalInput
    /**
     * Percentage of the quantity times the unit price, for example 10 or
     * '2.5'. The amount is rounded to two decimal places, and several
     * percentages do not build on each other.
     */
    readonly percentage?: InvoiceDecimalInput
    /** Without a reason and a code, the code is '95' for a discount. */
    readonly reason?: string
    /** UNTDID 5189 code, for example '95' for a discount. */
    readonly reasonCode?: string
}

/**
 * @experimental A charge of one line, with either an `amount` or a
 * `percentage`, and with a `reason` or a `reasonCode`.
 */
export interface InvoiceLineChargeInput extends InvoiceLineAllowanceInput {
    /** For example 'Express delivery'. */
    readonly reason?: string
    /** UNTDID 7161 code, for example 'FC' for freight. */
    readonly reasonCode?: string
}

/** @experimental An allowance of the whole invoice. */
export interface InvoiceAllowanceInput {
    /** Net amount. */
    readonly amount: InvoiceDecimalInput
    /** Defaults to the `tax` of the invoice. */
    readonly tax?: InvoiceTaxShorthand | InvoiceTaxInput
    /** Without a reason and a code, the code is '95' for a discount. */
    readonly reason?: string
    /** UNTDID 5189 code, for example '95' for a discount. */
    readonly reasonCode?: string
}

/**
 * @experimental A charge of the whole invoice, such as shipping, with a
 * `reason` or a `reasonCode`.
 */
export interface InvoiceChargeInput extends InvoiceAllowanceInput {
    /** For example 'Shipping'. */
    readonly reason?: string
    /** UNTDID 7161 code, for example 'FC' for freight. */
    readonly reasonCode?: string
}

/** @experimental The buyer transfers the amount to an account of the seller. */
export interface InvoiceCreditTransferInput {
    /** Credit transfer (30) or SEPA credit transfer (58, the default). */
    readonly meansCode?: '30' | '58'
    /** With or without spaces. Its length and check digits must be right. */
    readonly iban: string
    readonly accountName?: string
    readonly bic?: string
    readonly reference?: string
    readonly mandateReference?: never
    readonly creditorId?: never
    readonly debitedIban?: never
}

/**
 * @experimental The seller collects the amount from the account of the buyer,
 * on the due date if the invoice has one.
 */
export interface InvoiceDirectDebitInput {
    /** SEPA direct debit (59). */
    readonly meansCode: '59'
    /** The reference of the mandate that the buyer has given. */
    readonly mandateReference: string
    /**
     * The SEPA creditor identifier of the seller, with or without spaces. Its
     * length and check digits must be right.
     */
    readonly creditorId: string
    /**
     * The account of the buyer, with or without spaces. XRechnung requires it.
     * Its length and check digits must be right.
     */
    readonly debitedIban?: string
    readonly reference?: string
    readonly iban?: never
    readonly accountName?: never
    readonly bic?: never
}

/** @experimental How the invoice is paid; `meansCode` decides on the fields. */
export type InvoicePaymentInput =
    InvoiceCreditTransferInput | InvoiceDirectDebitInput

/** @experimental */
export interface InvoiceInput {
    readonly number: string
    /** Calendar date in YYYY-MM-DD format. */
    readonly issueDate: string
    readonly dueDate?: string
    /** Actual delivery or service date in YYYY-MM-DD format. */
    readonly deliveryDate?: string
    /** The address of the delivery, if it is not that of the buyer. */
    readonly delivery?: InvoiceDelivery
    /** The time that the invoice covers, for example a month. */
    readonly invoicingPeriod?: InvoicePeriod
    /** ISO 4217 currency code. */
    readonly currency: string
    readonly type?: InvoiceType
    /**
     * The invoices that this one corrects, credits or settles. A corrected
     * invoice needs at least one.
     */
    readonly precedingInvoices?: readonly InvoicePrecedingInvoice[]
    readonly seller: InvoicePartyInput
    readonly buyer: Omit<InvoicePartyInput, 'taxRegistrationId'>
    readonly buyerReference?: string
    /** The number of the order from the buyer. */
    readonly purchaseOrderReference?: string
    /** The number of the order at the seller. */
    readonly salesOrderReference?: string
    readonly contractReference?: string
    readonly projectReference?: string
    /** The number of the despatch advice, such as a delivery note. */
    readonly despatchAdviceReference?: string
    /**
     * VAT of every line, allowance and charge without its own: the rate in
     * percent, such as 19, or a name, such as `'reverse-charge'`.
     */
    readonly tax?: InvoiceTaxShorthand | InvoiceTaxInput
    readonly lines: readonly InvoiceLineInput[]
    /** What the whole invoice costs more, such as shipping. */
    readonly charges?: readonly InvoiceChargeInput[]
    /** What the whole invoice costs less. */
    readonly allowances?: readonly InvoiceAllowanceInput[]
    /**
     * What the buyer has already paid, including VAT, such as a down payment.
     * It reduces the amount due, but not the VAT. Above the total, the amount
     * due is negative.
     */
    readonly prepaidAmount?: InvoiceDecimalInput
    readonly payment?: InvoicePaymentInput
    readonly paymentTerms?: string
    readonly notes?: readonly string[]
}

type Changeable = Omit<InvoiceInput, 'type' | 'number' | 'issueDate'>

/**
 * @experimental What a credit note or a corrected invoice has instead of the
 * values of its invoice. A field with the value `undefined` is left out.
 */
export type InvoiceChanges = Pick<InvoiceInput, 'number' | 'issueDate'> & {
    readonly [Field in keyof Changeable]?: Changeable[Field] | undefined
}

/** @experimental */
export interface InvoiceLine extends Omit<InvoiceLineInput, 'unit'> {
    readonly id: string
    readonly quantity: string
    readonly unitCode: InvoiceUnitCode
    /** Net price per unit as a decimal string. */
    readonly unitPrice: string
    readonly charges: readonly InvoiceLineCharge[]
    readonly allowances: readonly InvoiceLineAllowance[]
    /** Quantity times unit price, plus the charges and minus the allowances. */
    readonly netAmount: string
    readonly tax: InvoiceTax
}

/** @experimental */
export interface InvoiceLineAllowance extends InvoiceLineAllowanceInput {
    /** Net amount as a decimal string. */
    readonly amount: string
    readonly percentage?: string
    /** With a `percentage`: the quantity times the unit price of the line. */
    readonly baseAmount?: string
}

/** @experimental */
export interface InvoiceLineCharge extends InvoiceLineChargeInput {
    /** Net amount as a decimal string. */
    readonly amount: string
    readonly percentage?: string
    /** With a `percentage`: the quantity times the unit price of the line. */
    readonly baseAmount?: string
}

/** @experimental */
export interface InvoiceAllowance extends InvoiceAllowanceInput {
    /** Net amount as a decimal string. */
    readonly amount: string
    readonly tax: InvoiceTax
}

/** @experimental */
export interface InvoiceCharge extends InvoiceChargeInput {
    /** Net amount as a decimal string. */
    readonly amount: string
    readonly tax: InvoiceTax
}

/** @experimental */
export interface InvoiceTaxSubtotal {
    readonly tax: InvoiceTax
    readonly taxableAmount: string
    readonly taxAmount: string
}

/** @experimental */
export interface InvoiceTotals {
    readonly lineNetAmount: string
    /** Allowances of the whole invoice, without those of single lines. */
    readonly allowanceTotal: string
    /** Charges of the whole invoice, without those of single lines. */
    readonly chargeTotal: string
    readonly taxExclusive: string
    readonly taxTotal: string
    readonly taxInclusive: string
    readonly prepaidAmount: string
    /** The total including VAT minus the prepaid amount; can be negative. */
    readonly payableAmount: string
}

/** @experimental Immutable invoice and monetary totals produced by createInvoice. */
export interface Invoice extends InvoiceInput {
    readonly [invoiceDocument]: (
        attributes: DocumentAttributes,
        profile: InvoiceProfile,
        sync?: boolean,
        validate?: InvoiceXmlCheck['validate'],
        signal?: AbortSignal,
    ) => PreparedInvoiceDocument
    readonly type: InvoiceType
    readonly precedingInvoices: readonly InvoicePrecedingInvoice[]
    readonly tax?: InvoiceTax
    readonly lines: readonly InvoiceLine[]
    readonly charges: readonly InvoiceCharge[]
    readonly allowances: readonly InvoiceAllowance[]
    readonly prepaidAmount?: string
    readonly payment?:
        | (InvoiceCreditTransferInput & { readonly meansCode: '30' | '58' })
        | InvoiceDirectDebitInput
    readonly notes: readonly string[]
    readonly taxBreakdown: readonly InvoiceTaxSubtotal[]
    readonly totals: InvoiceTotals
}
