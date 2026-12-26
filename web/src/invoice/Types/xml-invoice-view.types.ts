import type {
    XmlInvoiceAllowanceCharge,
    XmlInvoiceAmount,
    XmlInvoiceIdentifier,
    XmlInvoicePeriod,
    XmlInvoicePrice,
    XmlInvoiceQuantity,
    XmlInvoiceTax,
    XmlInvoiceValue,
} from './xml-invoice.types.ts'

type Format<Value> = (value: Value | undefined) => string | undefined

/** The formats of the values of one invoice XML, each undefined for an absent value. */
export interface XmlInvoiceText {
    readonly plain: Format<XmlInvoiceValue>
    readonly decimal: Format<XmlInvoiceValue>
    readonly rate: Format<XmlInvoiceValue>
    readonly money: Format<XmlInvoiceAmount>
    readonly date: Format<XmlInvoiceValue>
    readonly period: Format<XmlInvoicePeriod>
    /** A code with its name from `names` beside it, or alone. */
    readonly code: (
        value: XmlInvoiceValue | undefined,
        names: Readonly<Record<string, string>>,
    ) => string | undefined
    /** A country code with the name of the country beside it, or alone. */
    readonly country: Format<XmlInvoiceValue>
    /** An identifier with its scheme and the version of a classification list. */
    readonly identifier: (
        value: XmlInvoiceIdentifier | undefined,
        version?: XmlInvoiceValue,
    ) => string | undefined
    /** An account identifier, an IBAN in groups of four characters. */
    readonly account: Format<XmlInvoiceValue>
    /** A text and its code, such as a reason or an exemption. */
    readonly described: (
        description: XmlInvoiceValue | undefined,
        code: XmlInvoiceValue | undefined,
    ) => string | undefined
    /** A quantity with the name of its unit and the code beside it. */
    readonly quantity: Format<XmlInvoiceQuantity>
    readonly price: (price: XmlInvoicePrice) => string | undefined
    readonly tax: Format<XmlInvoiceTax>
    readonly basis: (entry: XmlInvoiceAllowanceCharge) => string | undefined
}

/**
 * A labelled entry of a generic section. Several values are lines of one
 * entry, such as those of an address.
 */
export interface XmlInvoiceField {
    readonly label: string
    readonly values: readonly string[]
}

/** Fields under a heading of their own, such as a party or a line item. */
export interface XmlInvoiceFieldGroup {
    readonly title: string
    readonly fields: readonly XmlInvoiceField[]
}

/**
 * The values of an invoice XML that the invoice components do not show, in
 * the generic sections of the PDF view.
 */
export interface XmlInvoiceDetails {
    /** Document, references and delivery: after the parties. */
    readonly document: readonly XmlInvoiceFieldGroup[]
    /** Document-level allowances and charges: after the line items. */
    readonly allowanceCharges: readonly XmlInvoiceField[]
    /** Payee and tax representative of the seller: at the end. */
    readonly parties: readonly XmlInvoiceFieldGroup[]
    /** What the line item table has no column for, per line: at the end. */
    readonly lines: readonly XmlInvoiceFieldGroup[]
}

/** The original file that the PDF view shows. */
export interface XmlInvoiceSource {
    readonly fileName: string
    /** SHA-256 of the bytes, in lowercase hexadecimal digits. */
    readonly sha256: string
}
