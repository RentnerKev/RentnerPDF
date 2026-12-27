// Compile-time checks for the input of createInvoice()
// (tsconfig.type-tests.json).
import type {
    Invoice,
    InvoiceInput,
    InvoiceLineInput,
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
] satisfies InvoiceLineInput[]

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
