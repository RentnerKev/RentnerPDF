import { invoiceError } from './validation.ts'

interface Decimal {
    readonly units: bigint
    readonly divisor: bigint
    readonly text: string
}

const decimalPattern = /^(\d{1,24})(?:\.(\d{1,12}))?$/u

export function readDecimal(
    value: unknown,
    path: string,
    maximumScale = 12,
): Decimal {
    const match = typeof value === 'string' ? decimalPattern.exec(value) : null
    if (match === null) {
        throw invoiceError(
            'INVOICE_INPUT',
            path,
            'Expected a non-negative decimal string with at most 24 integer and 12 fractional digits',
        )
    }

    const [, whole = '0', fraction = ''] = match
    let precision = fraction.length
    while (fraction[precision - 1] === '0') precision--
    const significant = fraction.slice(0, precision)
    if (significant.length > maximumScale) {
        throw invoiceError(
            'INVOICE_INPUT',
            path,
            `Expected at most ${maximumScale} fractional digits`,
        )
    }

    const integer = BigInt(whole)
    return {
        units: BigInt(whole + fraction),
        divisor: 10n ** BigInt(fraction.length),
        text:
            significant === '' ? String(integer) : `${integer}.${significant}`,
    }
}

/** Half-up rounding of an exact non-negative decimal quotient. */
export function roundDecimal(numerator: bigint, denominator: bigint): bigint {
    return (numerator * 2n + denominator) / (denominator * 2n)
}

/** A computed amount in units of one hundredth of the invoice currency. */
export function decimalAmount(cents: bigint): string {
    return `${cents / 100n}.${String(cents % 100n).padStart(2, '0')}`
}
