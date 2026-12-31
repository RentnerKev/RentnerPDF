const MAX_FORMATS = 32

/** The format for a key, which stays while it is among the last ones. */
export function cachedFormat<T>(
    cache: Map<string, T>,
    key: string,
    create: () => T,
): T {
    const cached = cache.get(key)
    if (cached !== undefined) return cached
    const format = create()
    if (cache.size >= MAX_FORMATS) {
        const oldest = cache.keys().next()
        if (!oldest.done) cache.delete(oldest.value)
    }
    cache.set(key, format)
    return format
}

/**
 * Takes the sign, grouping, decimal separator and currency placement from
 * Intl. The whole part stays a BigInt and the fractional digits stay text.
 */
function exactNumber(
    formatter: Intl.NumberFormat,
    digits: readonly string[],
    minimumFractionDigits: number,
) {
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

function createNumberFormats(locale: string, currency: string) {
    const currencyOptions = { style: 'currency', currency } as const
    const { minimumFractionDigits = 0 } = new Intl.NumberFormat(
        locale,
        currencyOptions,
    ).resolvedOptions()
    // Keep a fractional part in the pattern so we can substitute it ourselves.
    const fraction = { minimumFractionDigits: 1, maximumFractionDigits: 1 }
    const digitFormatter = new Intl.NumberFormat(locale, { useGrouping: false })
    const digits = Array.from({ length: 10 }, (_, digit) =>
        digitFormatter.format(digit),
    )
    return {
        decimal: exactNumber(
            new Intl.NumberFormat(locale, fraction),
            digits,
            0,
        ),
        money: exactNumber(
            new Intl.NumberFormat(locale, { ...currencyOptions, ...fraction }),
            digits,
            minimumFractionDigits,
        ),
    }
}

const numbers = new Map<string, ReturnType<typeof createNumberFormats>>()
const percentPatterns = new Map<string, Intl.NumberFormatPart[]>()
const dates = new Map<string, Intl.DateTimeFormat>()
const displayNames = new Map<string, Intl.DisplayNames>()

/** Locale-aware invoice display that preserves every input digit. */
export function invoiceNumberFormats(locale: string, currency: string) {
    // Intl language tags and currency codes cannot contain a NUL delimiter.
    return {
        ...cachedFormat(numbers, `${locale}\0${currency}`, () =>
            createNumberFormats(locale, currency),
        ),
    }
}

/** Applies the local percent pattern to an exact rate already in percentage points. */
export function invoiceRateFormat(
    locale: string,
    decimal: (rate: string) => string,
) {
    const pattern = cachedFormat(percentPatterns, locale, () =>
        new Intl.NumberFormat(locale, { style: 'percent' }).formatToParts(0),
    )
    return (rate: string): string =>
        pattern
            .map(({ type, value }) =>
                type === 'integer' ? decimal(rate) : value,
            )
            .join('')
}

const ibanPattern = /^[A-Z]{2}\d{2}[A-Z\d]{11,30}$/

export function isIban(account: string): boolean {
    return ibanPattern.test(account)
}

/** An IBAN in groups of four characters. */
export function formatIban(iban: string): string {
    return iban.replace(/(.{4})(?=.)/g, '$1 ')
}

/** An account identifier, an IBAN in groups of four characters. */
export function formatAccount(account: string): string {
    return isIban(account) ? formatIban(account) : account
}

/**
 * The name of a country (ISO 3166-1 alpha-2) or currency (ISO 4217) that the
 * runtime knows in a language, or undefined.
 */
export function displayName(
    locale: string,
    type: 'region' | 'currency',
    code: string,
): string | undefined {
    if (!(type === 'region' ? /^[A-Z]{2}$/ : /^[A-Z]{3}$/).test(code))
        return undefined
    try {
        return cachedFormat(
            displayNames,
            `${type} ${locale}`,
            () => new Intl.DisplayNames(locale, { type, fallback: 'none' }),
        ).of(code)
    } catch {
        // Engines without the names of this type.
        return undefined
    }
}

/** The locale of a document's `lang`, for the texts and numbers of its invoice. */
export function localeOf(lang: string | undefined): string {
    if (lang === undefined) return 'en'
    try {
        return new Intl.Locale(lang).toString()
    } catch (error) {
        if (!(error instanceof RangeError)) throw error
        // The metadata retains the original language for PDF validation.
        return 'en'
    }
}

/** Date-only invoice fields must keep their calendar day in every time zone. */
export function formatInvoiceDate(locale: string, date: string): string {
    const formatter = cachedFormat(
        dates,
        locale,
        () =>
            new Intl.DateTimeFormat(locale, {
                dateStyle: 'medium',
                timeZone: 'UTC',
            }),
    )
    return formatter.format(new Date(date))
}
