// Finds the labels of the pages and the values that they show.
import { isShortValue } from './invoice-compared-values.ts'
import { invoiceLabels } from './invoice-labels.ts'
import { pagePlace } from './invoice-page-text.ts'
import {
    accountAfter,
    amountTokens,
    compactAccount,
    dateTokens,
    identifierAfter,
    rateTokens,
} from './invoice-page-values.ts'
import type {
    InvoiceLabel,
    InvoiceLabelTarget,
    InvoicePageText,
    InvoiceValueKind,
    LabelledValue,
    PageToken,
    PageValues,
} from './Types/invoice-comparison.types.ts'

/** A label found on a page. */
interface LabelHit {
    readonly page: InvoicePageText
    readonly start: number
    readonly end: number
    readonly label: InvoiceLabel
}

/** How far after its label a value may stand on the same line. */
const labelReach = 64
/** How far before a label of VAT its rate may stand, as in `19 % MwSt.`. */
const rateReach = 16

const letterOrDigit = /[\p{L}\p{N}]/u
const digit = /\p{N}/u
/** Words that a cell may hold beside a short label. */
const cellWords: ReadonlySet<string> = new Set([
    'eur',
    'usd',
    'chf',
    'gbp',
    'nr',
    'no',
])

function isLetterOrDigit(char: string | undefined) {
    return char !== undefined && letterOrDigit.test(char)
}

/**
 * A short or common label starts its line or cell, and the rest of the cell
 * holds nothing but values with digits, currencies and punctuation.
 */
function standsAlone(text: string, start: number, end: number): boolean {
    let before = start - 1
    while (before >= 0 && (text[before] === ' ' || text[before] === '\u202f'))
        before--
    if (before >= 0 && text[before] !== '\n' && text[before] !== '\t')
        return false
    const cell = /[^\n\t]*/uy
    cell.lastIndex = end
    const rest = cell.exec(text)![0]
    return rest.split(/[ \u202f]+/u).every((word) => {
        if (digit.test(word)) return true
        const letters = word.replace(/[^\p{L}]/gu, '')
        return letters.length < 2 || cellWords.has(letters)
    })
}

/** The labels of a page; where two overlap, the longer one. */
function labelHits(page: InvoicePageText): LabelHit[] {
    const { text } = page
    const found: LabelHit[] = []
    for (const label of invoiceLabels)
        for (const match of text.matchAll(label.pattern)) {
            const start = match.index
            const end = start + match[0].length
            if (start === end || isLetterOrDigit(text[start - 1])) continue
            if (isLetterOrDigit(text[end - 1]) && isLetterOrDigit(text[end]))
                continue
            if (label.isGeneric && !standsAlone(text, start, end)) continue
            found.push({ page, start, end, label })
        }
    found.sort((a, b) => a.start - b.start || b.end - a.end)
    const kept: LabelHit[] = []
    for (const hit of found) {
        const last = kept.at(-1)
        if (!last || hit.start >= last.end) kept.push(hit)
    }
    return kept
}

/** Where the value of a label may stand: after it, on its line, before the next label. */
function reachOf(hits: readonly LabelHit[], index: number): number {
    const { page, end } = hits[index]!
    const lineEnd = page.text.indexOf('\n', end)
    return Math.min(
        lineEnd === -1 ? page.text.length : lineEnd,
        hits[index + 1]?.start ?? Infinity,
        end + labelReach,
    )
}

/** What labels of amounts name. */
const amountTargets: ReadonlySet<InvoiceLabelTarget> = new Set([
    'lineNet',
    'allowances',
    'charges',
    'taxExclusive',
    'taxTotal',
    'taxInclusive',
    'prepaid',
    'rounding',
    'payable',
    'taxableAmount',
    'taxAmount',
])

export function tokenRange({ start, end }: PageToken) {
    return [start, end] as const
}

/** The value of each kind that each label of a page shows. */
function labelledValues(
    page: InvoicePageText,
    tokens: PageValues['tokens'],
): Map<InvoiceValueKind, LabelledValue[]> {
    const hits = labelHits(page)
    const labelled = new Map<InvoiceValueKind, LabelledValue[]>()
    function add(
        kind: InvoiceValueKind,
        label: InvoiceLabel,
        range: readonly [number, number] | undefined,
        readings: (written: string) => readonly string[],
        further?: readonly PageToken[],
    ) {
        if (!range) return
        const place = pagePlace(page, ...range)
        const list = labelled.get(kind) ?? []
        list.push({
            label,
            place,
            readings: readings(page.text.slice(...range)),
            ...(further?.length && { further }),
        })
        labelled.set(kind, list)
    }
    hits.forEach((hit, index) => {
        const { label, start, end } = hit
        const reach = reachOf(hits, index)
        const names = new Set(label.names)
        function within(list: readonly PageToken[], from = end) {
            return list.filter(
                (token) => token.start >= from && token.start < reach,
            )
        }
        function after(list: readonly PageToken[], from = end) {
            return within(list, from)[0]
        }
        if (names.has('number')) {
            const range = identifierAfter(page, end)
            // A label as common as `Invoice` takes only a longer number.
            const isLong =
                range !== undefined &&
                (!label.isGeneric ||
                    !isShortValue('identifier', page.text.slice(...range)))
            add('identifier', label, isLong ? range : undefined, (written) => [
                written,
            ])
        }
        if (names.has('vatId') || names.has('iban')) {
            const range = accountAfter(
                page,
                end,
                names.has('iban') ? 'iban' : 'vatId',
            )
            add('account', label, range, (written) => [compactAccount(written)])
        }
        if (names.has('issueDate') || names.has('dueDate')) {
            // A due date may follow the date of a discount in its cell, as
            // in `Zahlbar bis 08.12.2026 mit 2 % Skonto, bis 31.12.2026`.
            const [token, ...later] = within(tokens.date)
            add(
                'date',
                label,
                token && tokenRange(token),
                () => token!.readings,
                names.has('dueDate')
                    ? later.filter(
                          (date) =>
                              !page.text
                                  .slice(token!.end, date.start)
                                  .includes('\t'),
                      )
                    : undefined,
            )
        }
        if (names.has('rate')) {
            // The rate may be part of the label, as in `zzgl. 19 % MwSt.`,
            // or stand right before it.
            const token =
                after(tokens.rate, start) ??
                tokens.rate.findLast(
                    (rate) =>
                        rate.end <= start &&
                        rate.end >= start - rateReach &&
                        !page.text.slice(rate.end, start).includes('\n'),
                )
            add(
                'rate',
                label,
                token && tokenRange(token),
                () => token!.readings,
            )
        }
        if (label.names.some((name) => amountTargets.has(name))) {
            const token = after(tokens.amount)
            add(
                'amount',
                label,
                token && tokenRange(token),
                () => token!.readings,
                token?.grouped && [token.grouped],
            )
        }
    })
    return labelled
}

/** The values that the text of each page has. */
export function pageValues(pages: readonly InvoicePageText[]): PageValues[] {
    const dates = dateTokens(pages)
    return pages.map((page) => {
        const tokens = {
            amount: amountTokens(page),
            rate: rateTokens(page),
            date: dates.get(page.page) ?? [],
        }
        return { page, tokens, labelled: labelledValues(page, tokens) }
    })
}
