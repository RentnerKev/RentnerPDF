// The text of the pages as the comparison with the invoice data reads it:
// the runs of the page content joined in reading order, folded for
// matching, with the way back to the runs for the marks on the pages.
import type { PdfTextRun } from '../../../viewer/core.ts'
import type { TextMark } from '../PdfViewer/Types/viewer-annotations.types.ts'
import { markMatch } from '../PdfViewer/viewer-annotations.ts'
import { runSeparator } from '../PdfViewer/viewer-search.ts'
import type {
    InvoicePagePlace,
    InvoicePageText,
} from './Types/invoice-comparison.types.ts'

/** Parts of a line further apart than this many text heights are cells. */
const cellGap = 1.5
/** Runs further apart across the line than this share of their height start a new line, as in the search. */
const lineGap = 0.55

const marks = /\p{M}+/uy
const dashes = /[\u2010-\u2015\u2212\ufe58\ufe63\uff0d]/u
// Thousands separators in amounts, kept apart from ordinary spaces.
const narrowSpaces = /[\u00a0\u2007\u2009\u202f]/u
const spaces = /\s/u

/**
 * A line break between runs on different lines, a tab between distant
 * parts of one line, and else the separator of the search.
 */
function separator(previous: PdfTextRun | undefined, run: PdfTextRun): string {
    if (!previous) return ''
    const angle = ((previous.angle ?? 0) * Math.PI) / 180
    const cos = Math.cos(angle)
    const sin = Math.sin(angle)
    const dx = run.x - previous.x
    const dy = run.y - previous.y
    const height = Math.min(previous.height, run.height)
    if (Math.abs(dy * cos - dx * sin) > height * lineGap) return '\n'
    const gap = dx * cos + dy * sin - previous.width
    return gap > height * cellGap ? '\t' : runSeparator(previous, run)
}

/**
 * Lower case in compatibility form, with `ß` as `ss`, every dash as `-`,
 * narrow and non-breaking spaces as U+202F and other white space as a
 * space; line breaks and tabs stay. `offsets` receives, for each character
 * of the result, the index of the character it comes from.
 */
export function foldInvoiceText(source: string, offsets?: number[]): string {
    let text = ''
    for (let index = 0; index < source.length;) {
        let next = index + (source.codePointAt(index)! > 0xffff ? 2 : 1)
        // A combining mark belongs to its base, even across runs.
        marks.lastIndex = next
        if (marks.test(source)) next = marks.lastIndex
        const char = source.slice(index, next)
        const folded =
            char === '\n' || char === '\t'
                ? char
                : narrowSpaces.test(char)
                  ? '\u202f'
                  : spaces.test(char)
                    ? ' '
                    : dashes.test(char)
                      ? '-'
                      : char
                            .normalize('NFKC')
                            .toLowerCase()
                            .replaceAll('ß', 'ss')
        text += folded
        if (offsets) for (let i = 0; i < folded.length; i++) offsets.push(index)
        index = next
    }
    return text
}

/** The text of a page from the runs of its content. */
export function invoicePageText(
    page: number,
    runs: readonly PdfTextRun[],
): InvoicePageText {
    let source = ''
    const starts = runs.map((run, index) => {
        source += separator(runs[index - 1], run)
        const start = source.length
        source += run.text
        return start
    })
    const offsets: number[] = []
    const text = foldInvoiceText(source, offsets)
    return { page, runs, source, starts, text, offsets }
}

/** Whether a page has any text, which a scanned page lacks. */
export function hasPageText({ runs }: InvoicePageText): boolean {
    return runs.some((run) => run.text.trim() !== '')
}

/** The run that holds a character of the source. */
function runAt(starts: readonly number[], offset: number): number {
    let low = 0
    let high = starts.length - 1
    while (low < high) {
        const middle = (low + high + 1) >> 1
        if (starts[middle]! <= offset) low = middle
        else high = middle - 1
    }
    return low
}

/** Where a range of the folded text begins in the source and where it ends. */
function sourceRange(
    { source, offsets }: InvoicePageText,
    start: number,
    end: number,
): readonly [number, number] {
    return [
        offsets[start]!,
        end < offsets.length ? offsets[end]! : source.length,
    ]
}

/** A place of a page with the text it has there. */
export function pagePlace(
    page: InvoicePageText,
    start: number,
    end: number,
): InvoicePagePlace {
    const [from, to] = sourceRange(page, start, end)
    return {
        page: page.page,
        start,
        end,
        shown: page.source.slice(from, to).replace(/\s+/gu, ' ').trim(),
    }
}

/** The boxes of a place, as the highlights of the reader have them. */
export function placeMark(
    page: InvoicePageText,
    { start, end }: InvoicePagePlace,
): TextMark {
    const { runs, starts } = page
    const [from, to] = sourceRange(page, start, end)
    const firstRun = runAt(starts, from)
    const lastRun = runAt(starts, to - 1)
    return markMatch(runs, {
        firstRun,
        start: from - starts[firstRun]!,
        lastRun,
        end: Math.min(runs[lastRun]!.text.length, to - starts[lastRun]!),
    })
}
