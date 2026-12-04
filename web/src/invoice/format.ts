/**
 * Takes the sign, grouping, decimal separator and currency placement from
 * Intl. The whole part stays a BigInt and the fractional digits stay text.
 */
const exactNumber = (
    formatter: Intl.NumberFormat,
    digitFormatter: Intl.NumberFormat,
    minimumFractionDigits: number,
) => {
    const digits = Array.from({ length: 10 }, (_, digit) =>
        digitFormatter.format(digit),
    )
    return (value: string): string => {
        const [whole = '0', fraction = ''] = value.split('.')
        const integer = BigInt(whole)
        const negativeZero = integer === 0n && whole.startsWith('-')
        const decimal = fraction
            .padEnd(minimumFractionDigits, '0')
            .replace(/[0-9]/g, (digit) => digits[Number(digit)] ?? digit)
        return formatter
            .formatToParts(negativeZero ? -0 : integer)
            .map(({ type, value: part }) => {
                if (type === 'fraction') return decimal
                if (type === 'decimal' && decimal === '') return ''
                return part
            })
            .join('')
    }
}

/** Locale-aware invoice display that preserves every input digit. */
export function invoiceNumberFormats(locale: string, currency: string) {
    const currencyOptions = { style: 'currency', currency } as const
    const { minimumFractionDigits = 0 } = new Intl.NumberFormat(
        locale,
        currencyOptions,
    ).resolvedOptions()
    // Keep a fractional part in the pattern so we can substitute it ourselves.
    const fraction = { minimumFractionDigits: 1, maximumFractionDigits: 1 }
    const digit = new Intl.NumberFormat(locale, { useGrouping: false })
    return {
        decimal: exactNumber(new Intl.NumberFormat(locale, fraction), digit, 0),
        money: exactNumber(
            new Intl.NumberFormat(locale, { ...currencyOptions, ...fraction }),
            digit,
            minimumFractionDigits,
        ),
    }
}

/** Applies the local percent pattern to an exact rate already in percentage points. */
export function invoiceRateFormat(
    locale: string,
    decimal: (rate: string) => string,
) {
    const pattern = new Intl.NumberFormat(locale, {
        style: 'percent',
    }).formatToParts(0)
    return (rate: string): string =>
        pattern
            .map(({ type, value }) =>
                type === 'integer' ? decimal(rate) : value,
            )
            .join('')
}

/** Date-only invoice fields must keep their calendar day in every time zone. */
export function formatInvoiceDate(locale: string, date: string): string {
    return new Intl.DateTimeFormat(locale, {
        dateStyle: 'medium',
        timeZone: 'UTC',
    }).format(new Date(date))
}
