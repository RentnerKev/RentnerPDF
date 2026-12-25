// The values that the text of the pages writes, as the comparison with the
// invoice data reads them. German and English numbers and dates count; each
// value must stand on its own and not be part of a longer number or word.
import type { InvoicePageText } from './Types/invoice-comparison.types.ts'

/** A value on a page and what it can mean, one reading for an unambiguous one. */
export interface PageToken {
    readonly start: number
    readonly end: number
    readonly readings: readonly string[]
    /**
     * The amount that ends with this one where a space or an apostrophe
     * groups its thousands, as `1 234,56` does with `234,56`.
     */
    readonly grouped?: PageToken
}

/** A date with the order of its day and month left open, as in `03/04/2026`. */
interface SlashDate extends PageToken {
    readonly dayFirst: string | undefined
    readonly monthFirst: string | undefined
}

const letterOrDigit = /[\p{L}\p{N}]/u
const digit = /\p{N}/u
const space = /[ \u202f]/u
const decimal = /^[+-]?(\d+)(?:\.(\d+))?$/

function isLetterOrDigit(char: string | undefined) {
    return char !== undefined && letterOrDigit.test(char)
}
function isDigit(char: string | undefined) {
    return char !== undefined && digit.test(char)
}

/**
 * A decimal number without sign, leading zeros and trailing zeros of its
 * fraction, so that `1234.50` and `1234.5` are the same.
 */
export function canonicalNumber(value: string): string | undefined {
    const match = decimal.exec(value.trim())
    if (!match) return undefined
    const whole = match[1]!.replace(/^0+(?=\d)/u, '')
    const fraction = (match[2] ?? '').replace(/0+$/u, '')
    return fraction ? `${whole}.${fraction}` : whole
}

/** A calendar date as `YYYY-MM-DD`, or undefined for a day it does not have. */
function isoDate(year: number, month: number, day: number): string | undefined {
    if (month < 1 || month > 12 || day < 1) return undefined
    if (day > new Date(Date.UTC(year, month, 0)).getUTCDate()) return undefined
    return `${String(year).padStart(4, '0')}-${String(month).padStart(2, '0')}-${String(day).padStart(2, '0')}`
}

/** A date of the XML, `YYYY-MM-DD`, if it is a day of the calendar. */
export function canonicalDate(value: string): string | undefined {
    const match = /^(\d{4})-(\d{2})-(\d{2})$/u.exec(value.trim())
    return match
        ? isoDate(Number(match[1]), Number(match[2]), Number(match[3]))
        : undefined
}

/** A number starts here and does not continue one before it, as `2026` does in `01.12.2026`. */
function opensNumber(text: string, start: number): boolean {
    const before = text[start - 1]
    if (isLetterOrDigit(before)) return false
    return !(
        before !== undefined &&
        '.,/-'.includes(before) &&
        isDigit(text[start - 2])
    )
}

/** A number ends here and does not go on, as `01.12` does in `01.12.2026`. */
function closesNumber(text: string, end: number): boolean {
    const after = text[end]
    if (isDigit(after)) return false
    return !(
        after !== undefined &&
        '.,/'.includes(after) &&
        isDigit(text[end + 1])
    )
}

// Thousands in groups of three with a point, a comma or a narrow space, and
// exactly two decimals after the other separator: `1.234,50`, `1,234.50`,
// `1234,50` or `1 234,50`. A number with three decimals, such as `1.234`,
// could be either, so it is no amount. It does not start inside a number.
const amountPattern =
    /(?<!\d[.,/-]?)[-+]?(?:\d{1,3}([.,\u202f])\d{3}(?:\1\d{3})*|\d+)([.,])(\d{2})(?!\d)/gu
// The same with thousands grouped by a space or an apostrophe, as in
// `1 234,50` or `1'234.50`. The text of a page joins its cells with a space
// as well, so this is only a further reading of the amount at its end:
// `MwSt 19 190,00` still shows `190,00`. Its first group has no leading
// zero and does not go on a number, date, time or word.
const groupedPattern =
    /(?<![\p{L}\p{N}.,:/-])[1-9]\d{0,2}([ '’])\d{3}(?:\1\d{3})*[.,]\d{2}(?!\d)/gu

/** The amounts of a page, which are no percentages. */
export function amountTokens({ text }: InvoicePageText): PageToken[] {
    const grouped = new Map<number, PageToken>()
    for (const match of text.matchAll(groupedPattern)) {
        const end = match.index + match[0].length
        // By the start of the amount at its end.
        grouped.set(end - 6, {
            start: match.index,
            end,
            readings: [
                canonicalNumber(
                    match[0].replaceAll(match[1]!, '').replace(',', '.'),
                )!,
            ],
        })
    }
    const tokens: PageToken[] = []
    for (const match of text.matchAll(amountPattern)) {
        const [written, thousands, separator] = match
        const start = match.index
        const end = start + written.length
        if (thousands === separator) continue
        if (!opensNumber(text, start) || !closesNumber(text, end)) continue
        // A percentage is a rate.
        if (/^[ \u202f]?%/u.test(text.slice(end, end + 2))) continue
        const digits = written
            .replace(/^[-+]/u, '')
            .replaceAll(thousands ?? '\0', '')
            .replace(separator!, '.')
        const group = grouped.get(start)
        tokens.push({
            start,
            end,
            readings: [canonicalNumber(digits)!],
            ...(group && { grouped: group }),
        })
    }
    return tokens
}

const ratePattern = /(\d{1,3}(?:[.,]\d{1,4})?)[ \u202f]?%/gu

/** The percentages of a page, such as `19 %` or `7,5%`. */
export function rateTokens({ text }: InvoicePageText): PageToken[] {
    const tokens: PageToken[] = []
    for (const match of text.matchAll(ratePattern)) {
        if (!opensNumber(text, match.index)) continue
        const rate = canonicalNumber(match[1]!.replace(',', '.'))!
        tokens.push({
            start: match.index,
            end: match.index + match[0].length,
            readings: [rate],
        })
    }
    return tokens
}

const months: readonly (readonly [prefix: string, month: number])[] = [
    ['jan', 1],
    ['jän', 1],
    ['feb', 2],
    ['mär', 3],
    ['mae', 3],
    ['mrz', 3],
    ['mar', 3],
    ['apr', 4],
    ['mai', 5],
    ['may', 5],
    ['jun', 6],
    ['jul', 7],
    ['aug', 8],
    ['sep', 9],
    ['okt', 10],
    ['oct', 10],
    ['nov', 11],
    ['dez', 12],
    ['dec', 12],
]
const monthNames =
    '(jan(?:uar|uary)?|jänner|jän|feb(?:ruar|ruary)?|märz|maerz|mrz|mar(?:ch)?|apr(?:il)?|mai|may|jun[ie]?|jul[iy]?|aug(?:ust)?|sept?(?:ember)?|okt(?:ober)?|oct(?:ober)?|nov(?:ember)?|dez(?:ember)?|dec(?:ember)?)(?!\\p{L})'
function monthOf(name: string) {
    return months.find(([prefix]) => name.startsWith(prefix))![1]
}

/** A year of two digits is one of this century. */
function yearOf(year: string) {
    return Number(year.length === 2 ? `20${year}` : year)
}

const datePatterns: readonly (readonly [
    pattern: RegExp,
    read: (groups: readonly string[]) => readonly (string | undefined)[],
])[] = [
    // 2026-12-01
    [
        /(\d{4})-(\d{1,2})-(\d{1,2})/gu,
        ([year, month, day]) => [
            isoDate(Number(year), Number(month), Number(day)),
        ],
    ],
    // 01.12.2026, 1. 12. 26
    [
        /(\d{1,2})\.[ \u202f]?(\d{1,2})\.[ \u202f]?(\d{4}|\d{2})/gu,
        ([day, month, year]) => [
            isoDate(yearOf(year!), Number(month), Number(day)),
        ],
    ],
    // 1 December 2026, 1. Dezember 2026, 01 Dec. 2026
    [
        new RegExp(
            `(\\d{1,2})\\.?[ \\u202f]*${monthNames}\\.?,?[ \\u202f]*(\\d{4})`,
            'gu',
        ),
        ([day, month, year]) => [
            isoDate(Number(year), monthOf(month!), Number(day)),
        ],
    ],
    // Dec 1, 2026, December 1st 2026
    [
        new RegExp(
            `${monthNames}\\.?[ \\u202f]*(\\d{1,2})(?:st|nd|rd|th)?,?[ \\u202f]*(\\d{4})`,
            'gu',
        ),
        ([month, day, year]) => [
            isoDate(Number(year), monthOf(month!), Number(day)),
        ],
    ],
]

const slashPattern = /(\d{1,2})\/(\d{1,2})\/(\d{4}|\d{2})/gu

/** Dates with slashes, whose order of day and month the document decides. */
function slashDates(text: string): SlashDate[] {
    const dates: SlashDate[] = []
    for (const match of text.matchAll(slashPattern)) {
        const start = match.index
        const end = start + match[0].length
        if (!opensNumber(text, start) || !closesNumber(text, end)) continue
        const [first, second, year] = [
            Number(match[1]),
            Number(match[2]),
            yearOf(match[3]!),
        ]
        const dayFirst = isoDate(year, second, first)
        const monthFirst = isoDate(year, first, second)
        const readings = [...new Set([dayFirst, monthFirst])].filter(
            (reading) => reading !== undefined,
        )
        if (readings.length)
            dates.push({ start, end, readings, dayFirst, monthFirst })
    }
    return dates
}

/**
 * The dates of the pages. Where a slash date can only be read one way,
 * such as `25/12/2026`, the other slash dates of the document follow it.
 * A date whose day is its month, such as `12/12/2026`, decides nothing.
 */
export function dateTokens(
    pages: readonly InvoicePageText[],
): ReadonlyMap<number, readonly PageToken[]> {
    const slashes = pages.map(({ text }) => slashDates(text))
    const orders = new Set(
        slashes
            .flat()
            .filter(
                ({ dayFirst, monthFirst }) =>
                    (dayFirst === undefined) !== (monthFirst === undefined),
            )
            .map(({ dayFirst }) => (dayFirst ? 'day' : 'month')),
    )
    const order = orders.size === 1 ? [...orders][0] : undefined
    return new Map(
        pages.map(({ page, text }, index) => {
            const tokens: PageToken[] = slashes[index]!.map((date) => {
                const reading =
                    order === 'day'
                        ? date.dayFirst
                        : order === 'month'
                          ? date.monthFirst
                          : undefined
                return reading && date.readings.length > 1
                    ? { start: date.start, end: date.end, readings: [reading] }
                    : date
            })
            for (const [pattern, read] of datePatterns)
                for (const match of text.matchAll(pattern)) {
                    const start = match.index
                    const end = start + match[0].length
                    if (!opensNumber(text, start) || !closesNumber(text, end))
                        continue
                    const readings = read(match.slice(1)).filter(
                        (reading) => reading !== undefined,
                    )
                    if (readings.length) tokens.push({ start, end, readings })
                }
            return [page, tokens.toSorted((a, b) => a.start - b.start)] as const
        }),
    )
}

function escape(value: string) {
    return value.replace(/[.*+?^${}()|[\]\\]/gu, '\\$&')
}

/** Ranges where a pattern matches, before the checks of their ends. */
function* ranges(text: string, pattern: RegExp) {
    for (const match of text.matchAll(pattern))
        if (match[0])
            yield [match.index, match.index + match[0].length] as const
}

const joiners = '-/_'

/**
 * Where an identifier, such as an invoice number, stands on its own. Next
 * to a letter or digit, or joined to one by `-`, `/`, `_` or a point before
 * a digit, it is part of a longer identifier, as `42` is in `RE-42`.
 */
export function identifierPlaces(
    { text }: InvoicePageText,
    folded: string,
): (readonly [number, number])[] {
    const pattern = new RegExp(
        escape(folded.trim()).replace(/\s+/gu, '[ \\u202f]+'),
        'gu',
    )
    return [...ranges(text, pattern)].filter(([start, end]) => {
        const before = text[start - 1]
        const after = text[end]
        if (isLetterOrDigit(before) || isLetterOrDigit(after)) return false
        if (
            before !== undefined &&
            joiners.includes(before) &&
            isLetterOrDigit(text[start - 2])
        )
            return false
        if (before === '.' && isDigit(text[start - 2])) return false
        if (
            after !== undefined &&
            joiners.includes(after) &&
            isLetterOrDigit(text[end + 1])
        )
            return false
        return !(after === '.' && isDigit(text[end + 1]))
    })
}

// What may stand between a name and the rest of its line.
const delimiters = '\n\t,;:|·•/()"„“”«»-'

/**
 * Where a name stands on its own: at the start or end of a line or a cell,
 * or beside punctuation such as `,` or `·`. `Muster GmbH` is not found in
 * `Muster GmbH & Co. KG` or in `Neue Muster GmbH`. Its words may wrap onto
 * the next line.
 */
export function namePlaces(
    { text }: InvoicePageText,
    folded: string,
): (readonly [number, number])[] {
    const pattern = new RegExp(
        escape(folded.trim()).replace(/\s+/gu, '\\s+'),
        'gu',
    )
    return [...ranges(text, pattern)].filter(([start, end]) => {
        let before = start - 1
        while (before >= 0 && space.test(text[before]!)) before--
        let after = end
        while (after < text.length && space.test(text[after]!)) after++
        const opens = before < 0 || delimiters.includes(text[before]!)
        const closes =
            after >= text.length ||
            delimiters.includes(text[after]!) ||
            (text[after] === '.' &&
                (after + 1 >= text.length || /\s/u.test(text[after + 1]!)))
        return opens && closes
    })
}

/** An account or VAT identifier without the spaces, points and dashes of its groups. */
export function compactAccount(folded: string) {
    return folded.replace(/[\s.\-/]/gu, '')
}

/**
 * Where an IBAN or a VAT identifier stands, written in one piece or in
 * groups, such as `DE02 1203 0000 0000 2020 51` or `DE 123 456 789`. A
 * further digit after a space would make it another one.
 */
export function accountPlaces(
    { text }: InvoicePageText,
    folded: string,
): (readonly [number, number])[] {
    const characters = compactAccount(folded).match(/./gsu) ?? []
    if (!characters.length) return []
    const pattern = new RegExp(
        characters.map(escape).join('[ \\u202f.\\-]?'),
        'gu',
    )
    return [...ranges(text, pattern)].filter(([start, end]) => {
        if (isLetterOrDigit(text[start - 1]) || isLetterOrDigit(text[end]))
            return false
        const after = text[end]
        return !(
            after !== undefined &&
            ' \u202f.-/'.includes(after) &&
            isDigit(text[end + 1])
        )
    })
}

// What may stand between a label and its value on the same line: spaces,
// cells, a colon, a number sign or a parenthesis, as in `Rechnungsnr.: RE-1`.
const filler = /[ \u202f\t:#(]*/uy
const identifierPattern = /[\p{L}\p{N}]+(?:[-/_.][\p{L}\p{N}]+)*/uy
// An IBAN: country, check digits, a group of letters for the bank in some
// countries, then groups that each have a digit, so that a following `BIC`
// is not taken in.
const ibanPattern =
    /[a-z]{2}\d{2}(?:[ \u202f]?[a-z]{4})?(?:[ \u202f]?(?=[a-z\d]{0,3}\d)[a-z\d]{1,4})*/uy
// A VAT identifier: country, then groups that each have a digit.
const vatIdPattern = /[a-z]{2}(?:[ \u202f.-]?(?=[a-z\d]*\d)[a-z\d]+)+/uy

/** The token that a pattern finds right after the filler at `from`. */
function stickyToken(
    text: string,
    from: number,
    pattern: RegExp,
): readonly [number, number] | undefined {
    filler.lastIndex = from
    filler.test(text)
    pattern.lastIndex = filler.lastIndex
    const match = pattern.exec(text)
    if (!match) return undefined
    const end = match.index + match[0].length
    return isLetterOrDigit(text[end]) ? undefined : [match.index, end]
}

/** An identifier with a digit right after a label, such as `RE-2026-1`. */
export function identifierAfter(
    { text }: InvoicePageText,
    from: number,
): readonly [number, number] | undefined {
    const token = stickyToken(text, from, identifierPattern)
    return token && digit.test(text.slice(...token)) ? token : undefined
}

/** An IBAN or VAT identifier right after a label. */
export function accountAfter(
    { text }: InvoicePageText,
    from: number,
    kind: 'iban' | 'vatId',
): readonly [number, number] | undefined {
    return stickyToken(text, from, kind === 'iban' ? ibanPattern : vatIdPattern)
}
