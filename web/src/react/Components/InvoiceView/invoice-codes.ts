// English names of the codes that the invoice view shows. The tables keep to
// the codes that invoices commonly use; another code is shown alone.

/** Invoice type codes (UNTDID 1001) of EN 16931, XRechnung and Factur-X. */
export const documentTypes: Readonly<Record<string, string>> = {
    261: 'Self-billed credit note',
    326: 'Partial invoice',
    380: 'Invoice',
    381: 'Credit note',
    383: 'Debit note',
    384: 'Corrected invoice',
    386: 'Prepayment invoice',
    389: 'Self-billed invoice',
    393: 'Factored invoice',
    396: 'Factored credit note',
    751: 'Invoice information for accounting purposes',
    875: 'Partial construction invoice',
    876: 'Partial final construction invoice',
    877: 'Final construction invoice',
}

/**
 * Units of measure of UN/ECE Recommendation 20, and the piece of
 * Recommendation 21, that invoices commonly use.
 */
export const unitNames: Readonly<Record<string, string>> = {
    C62: 'unit',
    H87: 'piece',
    EA: 'each',
    XPP: 'piece',
    SET: 'set',
    PR: 'pair',
    LS: 'lump sum',
    SEC: 'second',
    MIN: 'minute',
    HUR: 'hour',
    DAY: 'day',
    WEE: 'week',
    MON: 'month',
    ANN: 'year',
    GRM: 'gram',
    KGM: 'kilogram',
    TNE: 'tonne',
    MMT: 'millimetre',
    CMT: 'centimetre',
    MTR: 'metre',
    KMT: 'kilometre',
    MTK: 'square metre',
    MTQ: 'cubic metre',
    MLT: 'millilitre',
    LTR: 'litre',
    KWH: 'kilowatt hour',
    P1: 'percent',
}

/** Payment means codes (UNTDID 4461) of EN 16931. */
export const paymentMeans: Readonly<Record<string, string>> = {
    1: 'Not defined',
    10: 'Cash',
    20: 'Cheque',
    30: 'Credit transfer',
    31: 'Debit transfer',
    42: 'Payment to bank account',
    48: 'Bank card',
    49: 'Direct debit',
    54: 'Credit card',
    55: 'Debit card',
    57: 'Standing agreement',
    58: 'SEPA credit transfer',
    59: 'SEPA direct debit',
    68: 'Online payment service',
    97: 'Clearing between partners',
    ZZZ: 'Mutually defined',
}

/** VAT category codes (UNTDID 5305) of EN 16931. */
export const taxCategories: Readonly<Record<string, string>> = {
    S: 'Standard rate',
    Z: 'Zero-rated',
    E: 'Exempt',
    AE: 'Reverse charge',
    K: 'Intra-community supply',
    G: 'Export outside the EU',
    O: 'Outside the scope of VAT',
    L: 'Canary Islands IGIC',
    M: 'Ceuta and Melilla IPSI',
    B: 'Transferred VAT (Italy)',
}

/** The name of a code in a table, its own entries only. */
export const codeName = (
    names: Readonly<Record<string, string>>,
    code: string,
): string | undefined => (Object.hasOwn(names, code) ? names[code] : undefined)

const displayNames = new Map<'region' | 'currency', Intl.DisplayNames>()

/**
 * The English name of a country (ISO 3166-1 alpha-2) or currency (ISO 4217)
 * that the browser knows, or undefined.
 */
export function displayName(
    type: 'region' | 'currency',
    code: string,
): string | undefined {
    if (!(type === 'region' ? /^[A-Z]{2}$/ : /^[A-Z]{3}$/).test(code))
        return undefined
    try {
        let names = displayNames.get(type)
        if (names === undefined) {
            names = new Intl.DisplayNames('en', { type, fallback: 'none' })
            displayNames.set(type, names)
        }
        return names.of(code)
    } catch {
        // Engines without the names of this type.
        return undefined
    }
}
