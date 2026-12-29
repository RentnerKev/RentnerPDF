// The VAT categories (UNTDID 5305) that createInvoice() takes, and what the
// XML says about them.
import type { InvoiceTax, InvoiceTaxCategory } from './Types/invoice.types.ts'

const categories: Readonly<Record<InvoiceTaxCategory, string>> = {
    S: 'standard rate',
    Z: 'zero rate',
    E: 'exempt',
    AE: 'reverse charge',
    K: 'intra-community supply',
    G: 'export outside the EU',
    O: 'outside the scope of VAT',
}

/** The categories with their meanings, for a message. */
export function knownCategories(): string {
    const names = Object.entries(categories).map(
        ([code, name]) => `"${code}" (${name})`,
    )
    return `one of the VAT categories ${names.join(', ')}`
}

export function isTaxCategory(value: unknown): value is InvoiceTaxCategory {
    return typeof value === 'string' && Object.hasOwn(categories, value)
}

/** The exemption reason codes (VATEX) of the categories with only one reason. */
export const exemptionCodes: Readonly<
    Partial<Record<InvoiceTaxCategory, string>>
> = {
    AE: 'VATEX-EU-AE',
    K: 'VATEX-EU-IC',
    G: 'VATEX-EU-G',
    O: 'VATEX-EU-O',
}

/**
 * The rate of a line, allowance or charge in the XML, where the category O
 * must have none. The VAT breakdown always has one: XRechnung requires it.
 */
export function itemRate({ category, rate }: InvoiceTax): string | undefined {
    return category === 'O' ? undefined : rate
}
