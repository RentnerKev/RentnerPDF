import type { InvoiceInput } from '../../../web/src/invoice/Types/invoice.types.ts'
import type { InvoiceData } from '../scenarios/Types/scenario.types.ts'

// The S8 e-invoice batches: the library-neutral `InvoiceData` of a batch
// invoice as the input of RentnerPDF's `createInvoice()`, for a Factur-X
// XML of the profile EN 16931. Placeholder data only: the VAT IDs start
// with 0 after the country code, which no German VAT ID does, and the IBAN
// and BIC are the ones the footer prints, an account of zeros with matching
// check digits.

const countryCodes: Readonly<Record<string, string>> = { Germany: 'DE' }

const paymentDays = 14

/** `30.11.2026` as `2026-11-30`. */
function isoDate(date: string): string {
    const match = /^(\d{2})\.(\d{2})\.(\d{4})$/.exec(date)
    if (match === null) throw new Error(`Expected DD.MM.YYYY, got ${date}`)
    const [, day, month, year] = match
    return `${year}-${month}-${day}`
}

function addDays(date: string, days: number): string {
    const shifted = new Date(`${date}T00:00:00Z`)
    shifted.setUTCDate(shifted.getUTCDate() + days)
    return shifted.toISOString().slice(0, 10)
}

/** Integer cents as the decimal string of the invoice model, such as `45.00`. */
function decimal(cents: number): string {
    return `${Math.trunc(cents / 100)}.${String(cents % 100).padStart(2, '0')}`
}

/** `12345 Sample City`, `Germany` as the address of the invoice model. */
function address(party: InvoiceData['customer']) {
    const match = /^(\d{5}) (.+)$/.exec(party.city)
    const countryCode = countryCodes[party.country]
    if (match?.[1] === undefined || match[2] === undefined) {
        throw new Error(`Expected a postal code and a city, got ${party.city}`)
    }
    if (countryCode === undefined) {
        throw new Error(`No country code for ${party.country}`)
    }
    return {
        line1: party.street,
        postalCode: match[1],
        city: match[2],
        countryCode,
    }
}

/** The IBAN and BIC of the footer's bank line. */
function bankAccount(bankLine: string) {
    const match = /IBAN ([A-Z]{2}[\d ]+?) · BIC ([\dA-Z]+)/.exec(bankLine)
    if (match?.[1] === undefined || match[2] === undefined) {
        throw new Error(`Expected an IBAN and a BIC in ${bankLine}`)
    }
    return { iban: match[1].replaceAll(' ', ''), bic: match[2] }
}

/**
 * Batch invoice `invoice` as `createInvoice()` input: the same parties,
 * lines, prices and VAT rate as the printed S2 layout, a placeholder VAT
 * ID per party, the footer's bank account and 14 days to pay.
 */
export function eInvoiceInput(invoice: InvoiceData): InvoiceInput {
    const issueDate = isoDate(invoice.date)
    const tax = { category: 'S', rate: String(invoice.vatRatePercent) } as const
    const customerDigits = invoice.customerNumber.replaceAll(/\D/g, '')
    return {
        number: invoice.number,
        issueDate,
        dueDate: addDays(issueDate, paymentDays),
        currency: 'EUR',
        seller: {
            name: invoice.supplier.name,
            address: address(invoice.supplier),
            vatId: 'DE000000000',
        },
        buyer: {
            id: invoice.customerNumber,
            name: invoice.customer.name,
            address: address(invoice.customer),
            vatId: `DE${customerDigits.padStart(9, '0')}`,
        },
        lines: invoice.items.map((item) => ({
            id: String(item.position),
            name: item.description,
            quantity: String(item.quantity),
            unitCode: 'C62',
            unitPrice: decimal(item.unitPriceCents),
            tax,
        })),
        payment: {
            ...bankAccount(invoice.supplier.bankLine),
            accountName: invoice.supplier.name,
            reference: invoice.number,
        },
        paymentTerms: `Payable within ${paymentDays} days without deduction.`,
    }
}
