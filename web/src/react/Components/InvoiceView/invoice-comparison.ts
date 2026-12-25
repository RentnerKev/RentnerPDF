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
import type { XmlInvoice } from '../../../invoice/Types/xml-invoice.types.ts'
import type { PdfHighlight, PdfTextRun } from '../../../viewer/core.ts'
import type { ViewerAnnotation } from '../PdfViewer/Types/viewer-annotations.types.ts'
import type {
    ViewerMessage,
    ViewerText,
} from '../PdfViewer/Types/viewer-language.types.ts'
import {
    canonical,
    comparedValues,
    isShortValue,
} from './invoice-compared-values.ts'
import { evidenceOf } from './invoice-evidence.ts'
import { pageValues } from './invoice-page-labels.ts'
import { hasPageText, invoicePageText, placeMark } from './invoice-page-text.ts'
import type {
    Evidence,
    InvoiceComparedField,
    InvoiceComparedValue,
    InvoiceComparison,
    InvoiceComparisonStatus,
    InvoiceJump,
    InvoicePagePlace,
    InvoicePageText,
    InvoiceValueKind,
} from './Types/invoice-comparison.types.ts'

const statusOrder: readonly InvoiceComparisonStatus[] = [
    'different',
    'unclear',
    'missing',
    'match',
]
function noNumber(text: ViewerText) {
    return text('noNumber', 'The invoice data has no decimal number here.')
}
const invalid: Readonly<Partial<Record<InvoiceValueKind, ViewerMessage>>> = {
    amount: noNumber,
    rate: noNumber,
    date: (text) =>
        text('noDate', 'The invoice data has no date of the calendar here.'),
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

/** The entries of a list in a sentence. */
function listed(text: ViewerText, entries: readonly (string | number)[]) {
    return entries.length === 1
        ? String(entries[0])
        : `${entries.slice(0, -1).join(', ')} ${text('and', 'and')} ${entries.at(-1)}`
}

/** What the pages write, each once and in quotes. */
function quoted(text: ViewerText, places: readonly InvoicePagePlace[]) {
    return listed(
        text,
        [...new Set(places.map(({ shown }) => shown))].map((shown) =>
            text('quoted', `“${shown}”`, shown),
        ),
    )
}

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
            detail: (text) =>
                text(
                    'noPageText',
                    'The pages have no text to compare, as in a scan.',
                ),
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
            detail: (text) => {
                const values = quoted(text, differs)
                return text(
                    'valueAndOthers',
                    `The pages show it and ${values} under the same label.`,
                    values,
                )
            },
            places: [...same, ...differs],
        }
    if (differs.length)
        return {
            status: 'different',
            detail: (text) => {
                const values = quoted(text, differs)
                const { size } = new Set(differs.map(({ page }) => page))
                return text(
                    'otherValues',
                    `The ${size === 1 ? 'page shows' : 'pages show'} ${values}.`,
                    values,
                    size,
                )
            },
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
            detail: (text) => {
                const values = quoted(text, ambiguous)
                return text(
                    'ambiguousValues',
                    `The pages show ${values}, which can be read in more than one way.`,
                    values,
                )
            },
            places: ambiguous,
        }
    if (isShortValue(value.kind, wanted))
        return {
            status: 'unclear',
            detail: (text) =>
                text(
                    'shortValue',
                    'It is too short to look for without a label beside it.',
                ),
            places: [],
        }
    if (textless.length)
        return {
            status: 'unclear',
            detail: (text) => {
                const pages = textless.map((page) => page + 1)
                const isOne = pages.length === 1
                return text(
                    'notFoundWithoutText',
                    `It is not found. Page${isOne ? '' : 's'} ${listed(text, pages)} ha${isOne ? 's' : 've'} no text to compare.`,
                    pages,
                )
            },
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
    function highlightOf(place: InvoicePagePlace) {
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
        const { key, label, text } = value
        return {
            key,
            label,
            text,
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
export function comparePageRuns(
    invoice: XmlInvoice,
    pages: readonly (readonly PdfTextRun[])[],
): InvoiceComparison {
    return compareInvoice(
        invoice,
        pages.map((runs, page) => invoicePageText(page, runs)),
    )
}
