import type { DocumentAttributes } from '../../components/Types/props.types.ts'
import type { invoiceDocument } from '../document-symbol.ts'
import type { InvoiceXmlCheck } from './generated-xml.types.ts'
import type { PreparedInvoiceDocument } from './presentation.types.ts'
import type { InvoiceUnitCode } from './unit-code.types.ts'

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

/** @experimental Credit notes use positive quantities and amounts. */
export type InvoiceType = 'invoice' | 'credit-note'

/** @experimental Standard, zero-rated, exempt or reverse-charge VAT. */
export type InvoiceTaxCategory = 'S' | 'Z' | 'E' | 'AE'

/**
 * @experimental A decimal as a string or a number. A number counts with its
 * shortest decimal form, so `85.1` is exactly 85.1. One with more than 15
 * significant digits, such as `0.1 + 0.2`, fails.
 */
export type InvoiceDecimalInput = string | number

/** @experimental */
export interface InvoiceTaxInput {
    readonly category: InvoiceTaxCategory
    /** VAT percentage, for example 19 or '7.5'. */
    readonly rate: InvoiceDecimalInput
    readonly exemptionReason?: string
    readonly exemptionReasonCode?: string
}

/** @experimental */
export interface InvoiceTax extends InvoiceTaxInput {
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
    readonly quantity: InvoiceDecimalInput
    /**
     * UN/ECE unit of measure, for example 'C62' for one, 'HUR' for an hour,
     * 'DAY' for a day or 'MON' for a month.
     */
    readonly unitCode: InvoiceUnitCode
    /** Net price per unit. */
    readonly unitPrice: InvoiceDecimalInput
    /** Defaults to the `tax` of the invoice. */
    readonly tax?: InvoiceTaxInput
}

/** @experimental */
export interface InvoiceAllowanceInput {
    /** Net document-level allowance. */
    readonly amount: InvoiceDecimalInput
    /** Defaults to the `tax` of the invoice. */
    readonly tax?: InvoiceTaxInput
    readonly reason?: string
    readonly reasonCode?: string
}

/** @experimental */
export interface InvoicePaymentInput {
    /** Credit transfer (30) or SEPA credit transfer (58, the default). */
    readonly meansCode?: '30' | '58'
    /** With or without spaces. Its length and check digits must be right. */
    readonly iban: string
    readonly accountName?: string
    readonly bic?: string
    readonly reference?: string
}

/** @experimental */
export interface InvoiceInput {
    readonly number: string
    /** Calendar date in YYYY-MM-DD format. */
    readonly issueDate: string
    readonly dueDate?: string
    /** Actual delivery or service date in YYYY-MM-DD format. */
    readonly deliveryDate?: string
    /** ISO 4217 currency code. */
    readonly currency: string
    readonly type?: InvoiceType
    readonly seller: InvoicePartyInput
    readonly buyer: Omit<InvoicePartyInput, 'taxRegistrationId'>
    readonly buyerReference?: string
    /** VAT of every line and allowance without its own. */
    readonly tax?: InvoiceTaxInput
    readonly lines: readonly InvoiceLineInput[]
    readonly allowances?: readonly InvoiceAllowanceInput[]
    readonly payment?: InvoicePaymentInput
    readonly paymentTerms?: string
    readonly notes?: readonly string[]
}

/** @experimental */
export interface InvoiceLine extends InvoiceLineInput {
    readonly id: string
    readonly quantity: string
    /** Net price per unit as a decimal string. */
    readonly unitPrice: string
    readonly netAmount: string
    readonly tax: InvoiceTax
}

/** @experimental */
export interface InvoiceAllowance extends InvoiceAllowanceInput {
    /** Net document-level allowance as a decimal string. */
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
    readonly allowanceTotal: string
    readonly taxExclusive: string
    readonly taxTotal: string
    readonly taxInclusive: string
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
    readonly tax?: InvoiceTax
    readonly lines: readonly InvoiceLine[]
    readonly allowances: readonly InvoiceAllowance[]
    readonly payment?: InvoicePaymentInput & { readonly meansCode: '30' | '58' }
    readonly notes: readonly string[]
    readonly taxBreakdown: readonly InvoiceTaxSubtotal[]
    readonly totals: InvoiceTotals
}
