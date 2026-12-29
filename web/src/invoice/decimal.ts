import { expected } from './issues.ts'
import type { ReportMistake } from './Types/issue.types.ts'
import type { Decimal } from './Types/tax.types.ts'

const decimalPattern = /^(\d{1,24})(?:\.(\d{1,12}))?$/u

/** Every decimal of up to 15 significant digits survives as a number. */
const maximumNumberDigits = 15

/**
 * The digits of a number's shortest decimal form and how many of them are
 * fractional, or undefined for one that is negative, infinite or `NaN`.
 */
function numberDigits(value: number) {
    const match = /^(\d)(?:\.(\d+))?e([+-]\d+)$/u.exec(value.toExponential())
    if (match === null) return undefined
    const [, first = '', rest = '', exponent] = match
    return { digits: first + rest, scale: rest.length - Number(exponent) }
}

/** The decimal string of digits, without an exponent. */
function plainDecimal(digits: string, scale: number): string {
    if (scale <= 0) return digits + '0'.repeat(-scale)
    return `${digits.slice(0, -scale) || '0'}.${digits.slice(-scale).padStart(scale, '0')}`
}

function withoutLastZeros(digits: string): string {
    let end = digits.length
    while (digits[end - 1] === '0') end -= 1
    return digits.slice(0, end)
}

/** A non-negative decimal, or undefined after reporting what is wrong. */
export function readDecimal(
    value: unknown,
    path: string,
    report: ReportMistake,
    maximumScale = 12,
): Decimal | undefined {
    let source = value
    if (typeof value === 'number') {
        const number = numberDigits(value)
        if (number && number.digits.length > maximumNumberDigits) {
            report(
                path,
                `The number ${value} has more than ${maximumNumberDigits} significant digits, like the result of a floating-point calculation. Round it, for example with Number(value.toFixed(2)), or pass a decimal string`,
            )
            return undefined
        }
        source = number && plainDecimal(number.digits, number.scale)
    }
    const match =
        typeof source === 'string' ? decimalPattern.exec(source) : null
    if (match === null) {
        report(
            path,
            expected(
                'a non-negative number or decimal string with at most 24 integer and 12 fractional digits, such as 85.1 or "85.10"',
                value,
                typeof value === 'string' && value.includes(',')
                    ? 'Use a point as the decimal separator'
                    : '',
            ),
        )
        return undefined
    }

    const [, whole = '0', fraction = ''] = match
    const significant = withoutLastZeros(fraction)
    if (significant.length > maximumScale) {
        report(path, `Expected at most ${maximumScale} fractional digits`)
        return undefined
    }

    const integer = BigInt(whole)
    return {
        units: BigInt(whole + fraction),
        divisor: 10n ** BigInt(fraction.length),
        text:
            significant === '' ? String(integer) : `${integer}.${significant}`,
    }
}

/** An amount in hundredths, or undefined after reporting what is wrong. */
export function readCents(
    value: unknown,
    path: string,
    report: ReportMistake,
): bigint | undefined {
    const amount = readDecimal(value, path, report, 2)
    return amount && (amount.units * 100n) / amount.divisor
}

/** Half-up rounding of an exact non-negative decimal quotient. */
export function roundDecimal(numerator: bigint, denominator: bigint): bigint {
    return (numerator * 2n + denominator) / (denominator * 2n)
}

/** A computed amount in units of one hundredth of the invoice currency. */
export function decimalAmount(cents: bigint): string {
    // Only the amount due is negative, after a prepaid amount above the total.
    if (cents < 0n) return `-${decimalAmount(-cents)}`
    return `${cents / 100n}.${String(cents % 100n).padStart(2, '0')}`
}
