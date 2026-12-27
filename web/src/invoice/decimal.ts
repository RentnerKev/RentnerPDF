import { invoiceError } from './validation.ts'

interface Decimal {
    readonly units: bigint
    readonly divisor: bigint
    readonly text: string
}

const decimalPattern = /^(\d{1,24})(?:\.(\d{1,12}))?$/u

/** Every decimal of up to 15 significant digits survives as a number. */
const maximumNumberDigits = 15

/**
 * The shortest decimal form of a number without an exponent, or undefined for
 * one that is negative, infinite or `NaN`.
 */
function numberText(value: number, path: string): string | undefined {
    const match = /^(\d)(?:\.(\d+))?e([+-]\d+)$/u.exec(value.toExponential())
    if (match === null) return undefined
    const [, first = '', rest = '', exponent] = match
    const digits = first + rest
    if (digits.length > maximumNumberDigits) {
        throw invoiceError(
            'INVOICE_INPUT',
            path,
            `The number ${value} has more than ${maximumNumberDigits} significant digits, like the result of a floating-point calculation. Round it, for example with Number(value.toFixed(2)), or pass a decimal string`,
        )
    }
    const scale = rest.length - Number(exponent)
    if (scale <= 0) return digits + '0'.repeat(-scale)
    return `${digits.slice(0, -scale) || '0'}.${digits.slice(-scale).padStart(scale, '0')}`
}

export function readDecimal(
    value: unknown,
    path: string,
    maximumScale = 12,
): Decimal {
    const source = typeof value === 'number' ? numberText(value, path) : value
    const match =
        typeof source === 'string' ? decimalPattern.exec(source) : null
    if (match === null) {
        throw invoiceError(
            'INVOICE_INPUT',
            path,
            'Expected a non-negative number or decimal string with at most 24 integer and 12 fractional digits',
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
