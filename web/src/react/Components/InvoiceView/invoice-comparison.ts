// Compares the values of the invoice data with the text of the pages. It is
// a heuristic: it reads what the pages write and where, and it can be wrong
// about it. It does not validate the invoice.
//
// The rules:
// - Compared are the invoice number, the issue and due dates, the names and
//   VAT identifiers of the parties, the IBANs, the totals (allowances,
//   charges, prepaid and rounding amounts only when they are not zero) and
//   the rate, taxable amount and VAT amount of each VAT breakdown. A rate of
//   zero is left out, because pages name the exemption instead of `0 %`.
// - Numbers and dates count in German and English formats: `1.234,50`,
//   `1,234.50`, `1234,50`; `19 %`, `7,5%`; `01.12.2026`, `1.12.26`,
//   `2026-12-01`, `1 December 2026`, `1. Dezember 2026`, `Dec 1, 2026` and
//   slash dates. An amount has exactly two decimals, and its sign and
//   currency are not compared. Thousands grouped by a space or an
//   apostrophe, as in `1 234,50` or `1'234.50`, are a second reading: the
//   pages join cells with a space too, so `234,50` stays a reading as well.
//   A slash date reads as day first or month first only where another
//   slash date of the document decides the order, such as `25/12/2026`;
//   else it is ambiguous.
// - A value must stand on its own: `42` is not found in `RE-42` or `1424`,
//   and `Muster GmbH` not in `Muster GmbH & Co. KG`. A name must start and
//   end its line or cell, or stand beside punctuation.
// - A label of the pages, such as `Rechnungsnummer:` or `Amount due`, names
//   the value after it on the same line. A short or common label, such as
//   `Total` or `Datum`, counts only at the start of its line or cell and
//   with no other words in that cell. A label of the due date names each
//   date in the cell of the first one, as the date of a discount may come
//   first. A label shows the value when one of its readings is the value,
//   and else shows its dates or the first reading of its amount.
// - The status of a value, by the first rule that applies:
//   1. not comparable when no page has text, as in a scan;
//   2. not comparable when labels for the value show it and another value;
//   3. different when a label for the value shows another value. Where a
//      label can name several values, such as `VAT ID` for the seller and
//      the buyer, a value that belongs to one of the others does not count,
//      and neither does another value where this one is found elsewhere;
//   4. matching when a label shows the value, or else when the value
//      stands on its own anywhere on the pages;
//   5. not comparable when the pages write it only ambiguously, when it is
//      too short to look for without a label (fewer than four letters or
//      digits), or when it is not found but a page has no text;
//   6. not found.
import type {
    XmlInvoice,
    XmlInvoiceParty,
    XmlInvoiceValue,
} from '../../../invoice/Types/xml-invoice.ts'
import type { PdfHighlight, PdfTextRun } from '../../../viewer/core.ts'
import type { ViewerAnnotation } from '../../viewer-annotations.ts'
import { invoiceLabels } from './invoice-labels.ts'
import {
    foldInvoiceText,
    hasPageText,
    invoicePageText,
    pagePlace,
    placeMark,
} from './invoice-page-text.ts'
import {
    accountAfter,
    accountPlaces,
    amountTokens,
    canonicalDate,
    canonicalNumber,
    compactAccount,
    dateTokens,
    identifierAfter,
    identifierPlaces,
    namePlaces,
    rateTokens,
    type PageToken,
} from './invoice-page-values.ts'
import {
    accountText,
    amountText,
    dateText,
    plainText,
    rateText,
} from './invoice-text.ts'
import type {
    InvoiceComparedField,
    InvoiceComparedValue,
    InvoiceComparison,
    InvoiceComparisonStatus,
    InvoiceJump,
    InvoiceLabel,
    InvoiceLabelTarget,
    InvoicePagePlace,
    InvoicePageText,
    InvoiceValueKind,
} from './Types/invoice-comparison.ts'
import type { InvoiceText } from './Types/invoice-view.ts'

/** A label found on a page. */
interface LabelHit {
    readonly page: InvoicePageText
    readonly start: number
    readonly end: number
    readonly label: InvoiceLabel
}

/** The value of a kind that a label shows, in canonical form. */
interface LabelledValue {
    readonly label: InvoiceLabel
    readonly place: InvoicePagePlace
    readonly readings: readonly string[]
    /**
     * Further values that the label names, each at its own place: the later
     * dates in the cell of a label of the due date, or the amount with the
     * thousands before this one.
     */
    readonly further?: readonly PageToken[]
}

/** The values of a page, and the labels with the values they show. */
interface PageValues {
    readonly page: InvoicePageText
    readonly tokens: Readonly<
        Record<'amount' | 'rate' | 'date', readonly PageToken[]>
    >
    readonly labelled: ReadonlyMap<InvoiceValueKind, readonly LabelledValue[]>
}

/** What the pages say about one value. */
interface Evidence {
    readonly same: InvoicePagePlace[]
    readonly differs: InvoicePagePlace[]
    /** Another value under a label that can name several. */
    readonly mayDiffer: InvoicePagePlace[]
    readonly ambiguous: InvoicePagePlace[]
    readonly found: InvoicePagePlace[]
}

/** Values of fewer letters and digits are found only beside a label. */
const shortValue = 4
/** How far after its label a value may stand on the same line. */
const labelReach = 64
/** How far before a label of VAT its rate may stand, as in `19 % MwSt.`. */
const rateReach = 16

const ibanPattern = /^[A-Z]{2}\d{2}[A-Z\d]{11,30}$/u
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
const statusOrder: readonly InvoiceComparisonStatus[] = [
    'different',
    'unclear',
    'missing',
    'match',
]
const invalid: Readonly<Partial<Record<InvoiceValueKind, string>>> = {
    amount: 'The invoice data has no decimal number here.',
    rate: 'The invoice data has no decimal number here.',
    date: 'The invoice data has no date of the calendar here.',
}

const isLetterOrDigit = (char: string | undefined) =>
    char !== undefined && letterOrDigit.test(char)

const countLettersAndDigits = (value: string) =>
    value.match(/[\p{L}\p{N}]/gu)?.length ?? 0

const isZero = (value: XmlInvoiceValue | undefined) =>
    canonicalNumber(value?.value ?? '') === '0'

/** The canonical form of a value of the XML, which the pages must match. */
function canonical({ kind, value }: InvoiceComparedValue): string | undefined {
    switch (kind) {
        case 'amount':
        case 'rate':
            return canonicalNumber(value)
        case 'date':
            return canonicalDate(value)
        case 'account':
            return compactAccount(foldInvoiceText(value))
        case 'identifier':
            return foldInvoiceText(value).replace(/\s+/gu, '')
        case 'name':
            return foldInvoiceText(value).replace(/\s+/gu, ' ').trim()
    }
}

/** The values of the invoice that the comparison looks for. */
export function comparedValues(invoice: XmlInvoice): InvoiceComparedValue[] {
    const values: InvoiceComparedValue[] = []
    const add = (
        key: string,
        label: string,
        kind: InvoiceValueKind,
        target: InvoiceLabelTarget | undefined,
        xml: XmlInvoiceValue | undefined,
        text: InvoiceText | undefined,
    ) => {
        if (xml?.value && text)
            values.push({ key, label, kind, target, value: xml.value, text })
    }
    add(
        'number',
        'Invoice number',
        'identifier',
        'number',
        invoice.number,
        plainText(invoice.number),
    )
    add(
        'issueDate',
        'Issue date',
        'date',
        'issueDate',
        invoice.issueDate,
        dateText(invoice.issueDate),
    )
    add(
        'dueDate',
        'Due date',
        'date',
        'dueDate',
        invoice.dueDate,
        dateText(invoice.dueDate),
    )
    const parties: readonly (readonly [
        key: string,
        name: string,
        party: XmlInvoiceParty | undefined,
    ])[] = [
        ['seller', 'Seller', invoice.seller],
        ['buyer', 'Buyer', invoice.buyer],
        ['taxRepresentative', 'Tax representative', invoice.taxRepresentative],
    ]
    for (const [key, name, party] of parties) {
        if (key !== 'taxRepresentative')
            add(
                `${key}.name`,
                `${name} name`,
                'name',
                undefined,
                party?.name,
                plainText(party?.name),
            )
        add(
            `${key}.vatId`,
            `${name} VAT ID`,
            'account',
            'vatId',
            party?.vatId,
            plainText(party?.vatId),
        )
    }
    const ibans = invoice.payment.means
        .map((means) => means.creditTransfer?.accountId)
        .filter((account) => ibanPattern.test(account?.value ?? ''))
    ibans.forEach((account, index) =>
        add(
            `iban.${index}`,
            ibans.length === 1 ? 'IBAN' : `IBAN ${index + 1}`,
            'account',
            'iban',
            account,
            accountText(account),
        ),
    )
    const currency = invoice.currency?.value || undefined
    const { totals } = invoice
    const total = (
        key: keyof XmlInvoice['totals'],
        label: string,
        target: InvoiceLabelTarget,
        isOptional?: true,
    ) => {
        const value = totals[key]
        if (!isOptional || !isZero(value))
            add(
                `totals.${key}`,
                label,
                'amount',
                target,
                value,
                amountText(value, currency),
            )
    }
    total('lineNetAmount', 'Sum of line net amounts', 'lineNet')
    total('allowanceTotal', 'Allowances', 'allowances', true)
    total('chargeTotal', 'Charges', 'charges', true)
    total('taxExclusive', 'Total without VAT', 'taxExclusive')
    total('taxTotal', 'VAT', 'taxTotal')
    total('taxInclusive', 'Total with VAT', 'taxInclusive')
    total('prepaidAmount', 'Paid in advance', 'prepaid', true)
    total('roundingAmount', 'Rounding', 'rounding', true)
    total('payableAmount', 'Amount due', 'payable')
    const rates = invoice.taxBreakdown.map(
        ({ tax }) => rateText(tax?.rate)?.shown ?? tax?.category?.value ?? '',
    )
    invoice.taxBreakdown.forEach(({ tax, taxableAmount, taxAmount }, index) => {
        const rate = rates[index]!
        const category = tax?.category?.value
        // Two breakdowns of one rate differ by their category.
        const at =
            rates.indexOf(rate) !== rates.lastIndexOf(rate) && category
                ? `${rate} (${category})`
                : rate
        const key = `taxBreakdown.${index}`
        if (!isZero(tax?.rate))
            add(
                `${key}.rate`,
                'VAT rate',
                'rate',
                'rate',
                tax?.rate,
                rateText(tax?.rate),
            )
        add(
            `${key}.taxableAmount`,
            `Taxable amount at ${at}`,
            'amount',
            'taxableAmount',
            taxableAmount,
            amountText(taxableAmount, currency),
        )
        add(
            `${key}.taxAmount`,
            `VAT at ${at}`,
            'amount',
            'taxAmount',
            taxAmount,
            amountText(taxAmount, currency),
        )
    })
    return values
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

const tokenRange = ({ start, end }: PageToken) => [start, end] as const

/** The value of each kind that each label of a page shows. */
function labelledValues(
    page: InvoicePageText,
    tokens: PageValues['tokens'],
): Map<InvoiceValueKind, LabelledValue[]> {
    const hits = labelHits(page)
    const labelled = new Map<InvoiceValueKind, LabelledValue[]>()
    const add = (
        kind: InvoiceValueKind,
        label: InvoiceLabel,
        range: readonly [number, number] | undefined,
        readings: (written: string) => readonly string[],
        further?: readonly PageToken[],
    ) => {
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
        const within = (list: readonly PageToken[], from = end) =>
            list.filter((token) => token.start >= from && token.start < reach)
        const after = (list: readonly PageToken[], from = end) =>
            within(list, from)[0]
        if (names.has('number')) {
            const range = identifierAfter(page, end)
            // A label as common as `Invoice` takes only a longer number.
            const isLong =
                range !== undefined &&
                (!label.isGeneric ||
                    countLettersAndDigits(page.text.slice(...range)) >=
                        shortValue)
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
function pageValues(pages: readonly InvoicePageText[]): PageValues[] {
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

/** The places where a value stands on its own on a page. */
function foundPlaces(
    { page, tokens }: PageValues,
    value: InvoiceComparedValue,
    wanted: string,
    evidence: Evidence,
): void {
    const place = (range: readonly [number, number]) =>
        pagePlace(page, ...range)
    switch (value.kind) {
        case 'amount':
        case 'rate':
        case 'date':
            for (const token of tokens[value.kind]) {
                const shown = [token, token.grouped].find((each) =>
                    each?.readings.includes(wanted),
                )
                if (shown)
                    (shown.readings.length === 1
                        ? evidence.found
                        : evidence.ambiguous
                    ).push(place(tokenRange(shown)))
            }
            return
        case 'account':
            evidence.found.push(
                ...accountPlaces(page, foldInvoiceText(value.value)).map(place),
            )
            return
        case 'identifier':
            evidence.found.push(
                ...identifierPlaces(page, foldInvoiceText(value.value)).map(
                    place,
                ),
            )
            return
        case 'name':
            evidence.found.push(
                ...namePlaces(page, foldInvoiceText(value.value)).map(place),
            )
    }
}

/** What the labels and the text of the pages say about a value. */
function evidenceOf(
    pages: readonly PageValues[],
    values: readonly InvoiceComparedValue[],
    wanted: ReadonlyMap<InvoiceComparedValue, string>,
    value: InvoiceComparedValue,
): Evidence {
    const evidence: Evidence = {
        same: [],
        differs: [],
        mayDiffer: [],
        ambiguous: [],
        found: [],
    }
    const own = wanted.get(value)!
    const others = values.filter(
        (other) => other !== value && other.kind === value.kind,
    )
    for (const page of pages) {
        for (const {
            label,
            place,
            readings,
            further = [],
        } of page.labelled.get(value.kind) ?? []) {
            if (!value.target || !label.names.includes(value.target)) continue
            const shown = [
                { place, readings },
                ...further.map((token) => ({
                    place: pagePlace(page.page, ...tokenRange(token)),
                    readings: token.readings,
                })),
            ]
            const same = shown.find((each) => each.readings.includes(own))
            if (same) {
                ;(same.readings.length === 1
                    ? evidence.same
                    : evidence.ambiguous
                ).push(same.place)
                continue
            }
            // A value of another field that the label can name, or that a
            // common label sits beside, is no difference.
            const named = others.filter(
                (other) =>
                    (other.target && label.names.includes(other.target)) ||
                    label.isGeneric,
            )
            if (
                named.some((other) =>
                    shown.some((each) =>
                        each.readings.includes(wanted.get(other) ?? '\0'),
                    ),
                )
            )
                continue
            const isShared = others.some(
                (other) =>
                    other.target !== undefined &&
                    label.names.includes(other.target),
            )
            // A difference names the dates that the label compared, and
            // the plain reading of an amount.
            ;(isShared || label.isGeneric
                ? evidence.mayDiffer
                : evidence.differs
            ).push(
                ...(value.kind === 'date' ? shown : shown.slice(0, 1)).map(
                    (each) => each.place,
                ),
            )
        }
        const isShort =
            (value.kind === 'identifier' || value.kind === 'name') &&
            countLettersAndDigits(own) < shortValue
        if (!isShort) foundPlaces(page, value, own, evidence)
    }
    return evidence
}

/** Each place once, in the order of the pages. */
function uniquePlaces(places: readonly InvoicePagePlace[]): InvoicePagePlace[] {
    const seen = new Set<string>()
    return places
        .filter(({ page, start, end }) => {
            const key = `${page}:${start}:${end}`
            if (seen.has(key)) return false
            seen.add(key)
            return true
        })
        .toSorted((a, b) => a.page - b.page || a.start - b.start)
}

const quoted = (places: readonly InvoicePagePlace[]) => {
    const shown = [...new Set(places.map((place) => `“${place.shown}”`))]
    return shown.length === 1
        ? shown[0]
        : `${shown.slice(0, -1).join(', ')} and ${shown.at(-1)}`
}

const pageList = (pages: readonly number[]) =>
    pages.length === 1
        ? `Page ${pages[0]! + 1} has`
        : `Pages ${pages
              .slice(0, -1)
              .map((page) => page + 1)
              .join(', ')} and ${pages.at(-1)! + 1} have`

/** The status of a value by the rules at the top of this file. */
function decide(
    value: InvoiceComparedValue,
    wanted: string | undefined,
    evidence: Evidence | undefined,
    textless: readonly number[],
    pageCount: number,
): Pick<InvoiceComparedField, 'status' | 'detail'> & {
    readonly places: readonly InvoicePagePlace[]
} {
    if (wanted === undefined || evidence === undefined)
        return { status: 'unclear', detail: invalid[value.kind], places: [] }
    if (textless.length === pageCount)
        return {
            status: 'unclear',
            detail: 'The pages have no text to compare, as in a scan.',
            places: [],
        }
    const { same, ambiguous, found } = evidence
    const isFound = same.length > 0 || found.length > 0
    const differs = [
        ...evidence.differs,
        ...(isFound ? [] : evidence.mayDiffer),
    ]
    if (same.length && differs.length)
        return {
            status: 'unclear',
            detail: `The pages show it and ${quoted(differs)} under the same label.`,
            places: [...same, ...differs],
        }
    if (differs.length)
        return {
            status: 'different',
            detail: `The ${new Set(differs.map(({ page }) => page)).size === 1 ? 'page shows' : 'pages show'} ${quoted(differs)}.`,
            places: differs,
        }
    if (isFound)
        return {
            status: 'match',
            detail: undefined,
            places: same.length ? same : found,
        }
    if (ambiguous.length)
        return {
            status: 'unclear',
            detail: `The pages show ${quoted(ambiguous)}, which can be read in more than one way.`,
            places: ambiguous,
        }
    if (
        (value.kind === 'identifier' || value.kind === 'name') &&
        countLettersAndDigits(wanted) < shortValue
    )
        return {
            status: 'unclear',
            detail: 'It is too short to look for without a label beside it.',
            places: [],
        }
    if (textless.length)
        return {
            status: 'unclear',
            detail: `It is not found. ${pageList(textless)} no text to compare.`,
            places: [],
        }
    return { status: 'missing', detail: undefined, places: [] }
}

/**
 * Compares the values of an invoice with the text of its pages, and marks
 * where the pages show them or something else in their place.
 */
export function compareInvoice(
    invoice: XmlInvoice,
    pages: readonly InvoicePageText[],
): InvoiceComparison {
    const values = comparedValues(invoice)
    const wanted = new Map<InvoiceComparedValue, string>()
    for (const value of values) {
        const form = canonical(value)
        if (form) wanted.set(value, form)
    }
    const read = pageValues(pages)
    const textless = pages
        .filter((page) => !hasPageText(page))
        .map(({ page }) => page)
    const byPage = new Map(pages.map((page) => [page.page, page]))
    // A place that shows several values, such as two equal totals, is
    // marked once.
    const highlights = new Map<string, PdfHighlight>()
    const highlightOf = (place: InvoicePagePlace) => {
        const key = `${place.page}:${place.start}:${place.end}`
        const known = highlights.get(key)
        if (known) return known
        const { boxes, text } = placeMark(byPage.get(place.page)!, place)
        const highlight: PdfHighlight = {
            type: 'highlight',
            pageIndex: place.page,
            boxes,
            text,
        }
        if (boxes.length) highlights.set(key, highlight)
        return highlight
    }
    const fields = values.map((value): InvoiceComparedField => {
        const form = wanted.get(value)
        const { status, detail, places } = decide(
            value,
            form,
            form === undefined
                ? undefined
                : evidenceOf(read, values, wanted, value),
            textless,
            pages.length,
        )
        const jumps: InvoiceJump[] = []
        for (const place of uniquePlaces(places)) {
            const [box] = highlightOf(place).boxes
            if (box && jumps.at(-1)?.page !== place.page)
                jumps.push({ page: place.page, top: box.y, left: box.x })
        }
        return {
            key: value.key,
            label: value.label,
            text: value.text,
            status,
            detail,
            jumps,
        }
    })
    return {
        fields: fields.toSorted(
            (a, b) =>
                statusOrder.indexOf(a.status) - statusOrder.indexOf(b.status),
        ),
        marks: [...highlights.values()].map(
            (annotation, index): ViewerAnnotation => ({
                id: -1 - index,
                annotation,
            }),
        ),
    }
}

/**
 * Compares an invoice with the text runs of each page, as the viewer reads
 * them. The invoice tab loads this code while it reads the pages.
 */
export const comparePageRuns = (
    invoice: XmlInvoice,
    pages: readonly (readonly PdfTextRun[])[],
): InvoiceComparison =>
    compareInvoice(
        invoice,
        pages.map((runs, page) => invoicePageText(page, runs)),
    )
