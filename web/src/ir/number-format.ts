import type { NumberFormat } from './ir.generated.ts'

/**
 * The currencies whose minor unit has not two digits (ISO 4217). Runtimes
 * disagree about some others, such as the Hungarian forint, and a table reads
 * its values in the minor unit.
 */
const minorUnitDigits: readonly (readonly [number, string])[] = [
    [0, 'BIF CLP DJF GNF ISK JPY KMF KRW PYG RWF UGX UYI VND VUV XAF XOF XPF'],
    [3, 'BHD IQD JOD KWD LYD OMR TND'],
    [4, 'CLF UYW'],
]

function isDigits({ type }: Intl.NumberFormatPart): boolean {
    return type === 'integer' || type === 'fraction'
}

function join(parts: readonly Intl.NumberFormatPart[]): string {
    return parts.map(({ value }) => value).join('')
}

/** The most decimal places that the engine writes. */
const maxMinorUnits = 18

/** Long enough to show how a locale groups the digits of large amounts. */
const sample = 123_456_789_012

/**
 * The format of amounts in `currency` as `locale` writes them, for the
 * columns of a `Table` and for {@link formatAmount}:
 * `numberFormat('de-DE', 'EUR')` writes 123456 cents as `1.234,56 €`.
 *
 * Values are in the currency's minor unit (ISO 4217): cents for euros, yen
 * for yen. The rest comes from the runtime's `Intl`. Negative amounts start
 * with the minus sign. Throws a `RangeError` for a locale that `Intl` does
 * not know, for a `currency` that is not three letters, and for amounts that
 * a `NumberFormat` cannot express: other digits than 0 to 9, or groups of
 * other than three digits as in India.
 */
export function numberFormat(locale: string, currency: string): NumberFormat {
    const digits =
        minorUnitDigits.find(([, codes]) =>
            codes.split(' ').includes(currency.toUpperCase()),
        )?.[0] ?? 2
    if (Intl.NumberFormat.supportedLocalesOf(locale).length === 0) {
        // Intl would take the locale of the machine.
        throw new RangeError(
            `This runtime does not know the number formats of the locale "${locale}"`,
        )
    }
    const intl = new Intl.NumberFormat(locale, {
        style: 'currency',
        currency,
        minimumFractionDigits: digits,
        maximumFractionDigits: digits,
        // Also for four digits, which some locales leave ungrouped.
        useGrouping: true,
    })
    const amount = sample / 10 ** digits
    const parts = intl.formatToParts(amount)
    function valueOf(type: 'decimal' | 'group'): string {
        return parts.find((part) => part.type === type)?.value ?? ''
    }
    const format: NumberFormat = {
        minorUnits: digits,
        decimal: valueOf('decimal'),
        group: valueOf('group'),
        prefix: join(parts.slice(0, parts.findIndex(isDigits))),
        suffix: join(parts.slice(parts.findLastIndex(isDigits) + 1)),
    }
    const expected = join(parts)
    if (formatAmount(sample, format) !== expected) {
        throw new RangeError(
            `A NumberFormat cannot write amounts like "${expected}" (${locale}, ${currency}): it has the digits 0 to 9 in groups of three. Write one yourself, such as { minorUnits: ${digits}, decimal: '.', group: ',', suffix: ' ${currency}' }`,
        )
    }
    return format
}

/**
 * An amount in integer minor units as the cells of a `Table` show it with
 * the same `format`, for example for a total outside the table:
 * `formatAmount(123456, numberFormat('de-DE', 'EUR'))` is `1.234,56 €`.
 */
export function formatAmount(amount: number, format: NumberFormat): string {
    if (!Number.isSafeInteger(amount)) {
        throw new RangeError(
            `${amount} is not a safe integer; use minor units, such as cents`,
        )
    }
    const {
        minorUnits = 0,
        decimal = '.',
        group = '',
        prefix = '',
        suffix = '',
    } = format
    if (
        !Number.isInteger(minorUnits) ||
        minorUnits < 0 ||
        minorUnits > maxMinorUnits
    ) {
        throw new RangeError(
            `minorUnits must be an integer from 0 to ${maxMinorUnits}; got ${minorUnits}`,
        )
    }
    const digits = String(Math.abs(amount)).padStart(minorUnits + 1, '0')
    const end = digits.length - minorUnits
    const integer = digits
        .slice(0, end)
        .replaceAll(/\B(?=(?:\d{3})+$)/g, () => group)
    const fraction = minorUnits > 0 ? decimal + digits.slice(end) : ''
    return `${amount < 0 ? '-' : ''}${prefix}${integer}${fraction}${suffix}`
}
