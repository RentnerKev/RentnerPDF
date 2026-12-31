import type {
    InvoiceTax,
    InvoiceTaxInput,
    InvoiceTaxShorthand,
} from './invoice.types.ts'

/** The `tax` of an invoice, a line, an allowance or a charge. */
export type TaxValue = InvoiceTaxShorthand | InvoiceTaxInput

/** A non-negative decimal of the input, exactly. */
export interface Decimal {
    readonly units: bigint
    readonly divisor: bigint
    readonly text: string
}

/** A VAT with its rate as an exact decimal. */
export interface ReadTax {
    readonly tax: InvoiceTax
    readonly rate: Decimal
}

/** The VAT of the invoice for lines, allowances and charges without their own. */
export interface DefaultTax {
    /** False if the input has none, true also for a wrong one. */
    readonly given: boolean
    readonly read: ReadTax | undefined
}

interface TaxGroup extends ReadTax {
    readonly taxableCents: bigint
}

/** The net amounts so far by VAT category and rate. */
export type TaxGroups = Map<string, TaxGroup>
