// The QR code with which a banking app fills in a transfer: the "Quick
// Response Code" of the European Payments Council (EPC069-12, version 3.1),
// known as GiroCode in Germany and as "Zahlen mit Code" in Austria.
import { isCreditorReference, isInEea } from './iban.ts'
import { invoiceLabels } from './labels.ts'
import type { InvoicePresentation } from './Types/presentation.types.ts'

/** The largest amount in euros that a SEPA transfer takes. */
const MOST = 999_999_999.99
/** The bytes that the guideline allows, which fit version 13 of a QR code. */
const MOST_BYTES = 331
/**
 * The bytes for the name: 70 letters of any European script. More of them, as
 * for emoji, would leave no room for the reference.
 */
const NAME_BYTES = 140

function byteLength(text: string): number {
    return new TextEncoder().encode(text).length
}

/** One line of at most `length` characters and `bytes` bytes. */
function line(text: string, length: number, bytes: number): string {
    const characters = Array.from(text.replace(/\s+/gu, ' ').trim())
    let left = bytes
    const end = characters.findIndex((character, index) => {
        left -= byteLength(character)
        return index === length || left < 0
    })
    return characters
        .slice(0, end === -1 ? undefined : end)
        .join('')
        .trim()
}

/** The reference for the seller, as a structured one if it is one. */
function withReference(start: string, reference: string): string {
    const compact = reference.replace(/\s/gu, '').toUpperCase()
    // The purpose, which nobody needs, stays empty in both.
    if (isCreditorReference(compact)) return `${start}\n\n${compact}`
    const text = `${start}\n\n\n`
    return text + line(reference, 140, MOST_BYTES - byteLength(text))
}

/**
 * The content of the payment code and what it is, or `undefined` for an
 * invoice that nobody pays with a SEPA transfer: a credit note, one without
 * an amount due, in another currency, by direct debit or without an account.
 * Outside of the EEA, a transfer needs the BIC as well.
 */
export function paymentCode(
    presentation: InvoicePresentation,
): { readonly value: string; readonly alt: string } | undefined {
    if ('rows' in presentation) return undefined
    const { invoice, locale } = presentation
    const { type, currency, payment, seller, number, totals } = invoice
    const amount = Number(totals.payableAmount)
    if (
        type === 'credit-note' ||
        currency !== 'EUR' ||
        payment?.iban === undefined ||
        !(amount > 0 && amount <= MOST)
    ) {
        return undefined
    }
    const iban = payment.iban.toUpperCase()
    const bic = payment.bic?.replace(/\s/gu, '').toUpperCase()
    if (!bic && !isInEea(iban)) return undefined
    const start = [
        'BCD',
        // The version in which the BIC is optional in the EEA, then UTF-8.
        '002',
        '1',
        'SCT',
        bic,
        line(payment.accountName ?? seller.name, 70, NAME_BYTES),
        iban,
        `EUR${totals.payableAmount}`,
    ].join('\n')
    return {
        value: withReference(start, payment.reference ?? number),
        alt: invoiceLabels(locale).paymentCode,
    }
}
