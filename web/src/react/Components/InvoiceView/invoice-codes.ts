// English names of the codes that the invoice view shows. The tables keep to
// the codes that invoices commonly use; another code is shown alone. The
// language of the viewer brings its own names. The units have theirs in
// `unit-names.ts`, which the invoice components share.
import type { ViewerText } from '../PdfViewer/Types/viewer-language.types.ts'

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

/** The names of the syntaxes of EN 16931. */
export const syntaxNames: Readonly<Record<string, string>> = {
    cii: 'Cross Industry Invoice (CII)',
    'ubl-invoice': 'UBL invoice',
    'ubl-credit-note': 'UBL credit note',
}

/** The name of a code in the first table that has one of its own. */
export function codeName(
    code: string,
    ...tables: readonly (Readonly<Record<string, string>> | undefined)[]
): string | undefined {
    return tables.find(
        (table) => table?.[code] && Object.hasOwn(table, code),
    )?.[code]
}

/** The name of a syntax in the language of the viewer. */
export function syntaxName({ language }: ViewerText, syntax: string): string {
    return codeName(syntax, language.syntaxes, syntaxNames) ?? syntax
}
