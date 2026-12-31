// The VAT categories (UNTDID 5305) that createInvoice() takes, and what the
// XML says about them.
import type {
    InvoiceTax,
    InvoiceTaxCategory,
    InvoiceTaxName,
} from './Types/invoice.types.ts'

/** What an application writes for a category without VAT. */
const categoryNames: Readonly<Record<InvoiceTaxName, InvoiceTaxCategory>> = {
    'zero-rated': 'Z',
    exempt: 'E',
    'reverse-charge': 'AE',
    'intra-community-supply': 'K',
    export: 'G',
    'outside-scope': 'O',
}

/** The names of the categories without VAT. */
export const taxNames: readonly string[] =
    /* @__PURE__ */ Object.keys(categoryNames)

/** The code of a category; `undefined` for a value that names none. */
export function taxCategory(value: unknown): InvoiceTaxCategory | undefined {
    if (typeof value !== 'string') return undefined
    if (Object.hasOwn(categoryNames, value))
        return categoryNames[value as InvoiceTaxName]
    const codes: readonly string[] = Object.values(categoryNames)
    return value === 'S' || codes.includes(value)
        ? (value as InvoiceTaxCategory)
        : undefined
}

/** The name of a category without VAT. */
export function taxNameOf(category: InvoiceTaxCategory): string | undefined {
    return taxNames.find((name) => taxCategory(name) === category)
}

/** The categories as words and codes, for a message. */
export function knownCategories(): string {
    const names = Object.entries(categoryNames).map(
        ([name, code]) => `"${name}" (${code})`,
    )
    return `one of the VAT categories "S" (standard rate), ${names.join(', ')}`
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
