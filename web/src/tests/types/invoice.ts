// Compile-time checks for the input of createInvoice()
// (tsconfig.type-tests.json).
import type {
    Invoice,
    InvoiceInput,
    InvoiceLineInput,
    InvoicePaymentInput,
    InvoiceTaxShorthand,
    InvoiceUnit,
    InvoiceUnitCode,
} from '../../index.ts'

// Numbers and strings, with and without the VAT of a line.
export const lines = [
    { name: 'Service', quantity: 1.5, unitCode: 'HUR', unitPrice: '85.10' },
    {
        name: 'Book',
        quantity: '2',
        unitCode: 'XBX',
        unitPrice: 9.95,
        tax: { category: 'S', rate: 7 },
    },
    { name: 'Travel', quantity: 80, unit: 'km', unitPrice: 0.5, tax: 19 },
    { name: 'Licence', quantity: 1, unitPrice: 50, tax: 'reverse-charge' },
    {
        name: 'Course',
        quantity: 1,
        unitPrice: 50,
        tax: { category: 'exempt', exemptionReason: 'Education' },
    },
] satisfies InvoiceLineInput[]

// Only the names, so that the editor completes them and finds a wrong one.
// @ts-expect-error: a name of a unit is in the singular
export const hours: InvoiceUnit = 'hours'
// @ts-expect-error: `unit` has names, `unitCode` has codes
export const hourCode: InvoiceUnit = 'HUR'
// @ts-expect-error: a rate alone is a number
export const rate: InvoiceTaxShorthand = '19'
// @ts-expect-error: the names have hyphens
export const reverseCharge: InvoiceTaxShorthand = 'reverse charge'

// The common codes are literals of the type, so that the editor completes
// them, and every other code is still a string.
type CommonCodes = Extract<InvoiceUnitCode, 'C62' | 'HUR' | 'DAY' | 'MON'>
export const common: Record<CommonCodes, true> = {
    C62: true,
    HUR: true,
    DAY: true,
    MON: true,
}
export const other: InvoiceUnitCode = 'XBX'
// @ts-expect-error: a unit code is text
export const wrong: InvoiceUnitCode = 62

// The means of payment decide on the other fields.
const iban = 'DE02120300000000202051'
const creditorId = 'DE98ZZZ09999999999'
export const payments: InvoicePaymentInput[] = [
    { iban },
    { meansCode: '30', iban, bic: 'BYLADEM1001', accountName: 'Example' },
    { meansCode: '59', mandateReference: 'M-1042', creditorId },
    {
        meansCode: '59',
        mandateReference: 'M-1042',
        creditorId,
        debitedIban: iban,
        reference: 'INV-42',
    },
]
export const wrongPayments: InvoicePaymentInput[] = [
    // @ts-expect-error: a transfer needs the account of the seller
    { meansCode: '58' },
    // @ts-expect-error: a transfer has no mandate
    { iban, mandateReference: 'M-1042' },
    // @ts-expect-error: a direct debit needs its code
    { mandateReference: 'M-1042', creditorId },
    // @ts-expect-error: a direct debit needs a mandate
    { meansCode: '59', creditorId },
    // @ts-expect-error: a direct debit has no account of the seller
    { meansCode: '59', mandateReference: 'M-1042', creditorId, iban },
]

// An invoice has decimal strings and the VAT of every line, whatever its input.
export function invoiceValues(invoice: Invoice): string[] {
    return [
        ...invoice.lines.flatMap((line) => [
            line.quantity,
            line.unitPrice,
            line.tax.rate,
        ]),
        ...invoice.allowances.flatMap(({ amount, tax }) => [amount, tax.rate]),
    ]
}

/** An invoice is an input too, for example to change its number. */
export function renumbered(invoice: Invoice, number: string): InvoiceInput {
    return { ...invoice, number }
}
