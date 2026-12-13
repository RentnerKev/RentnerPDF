import type { PdfTextRun } from '../viewer/core.ts'

export interface PdfSearchMatch {
    readonly page: number
    readonly firstRun: number
    readonly lastRun: number
    readonly start: number
    readonly end: number
    readonly x: number
    readonly y: number
}

// Split words are common in PDFs (font changes, kerning and individual
// positioning operators). Keep adjacent fragments together and make real
// gaps and line breaks searchable as a single space.
export function runSeparator(
    previous: PdfTextRun | undefined,
    run: PdfTextRun,
): string {
    if (!previous || /\s$/u.test(previous.text) || /^\s/u.test(run.text))
        return ''
    const angle = ((previous.angle ?? 0) * Math.PI) / 180
    const dx = run.x - previous.x
    const dy = run.y - previous.y
    const height = Math.min(previous.height, run.height)
    if (Math.abs(dy * Math.cos(angle) - dx * Math.sin(angle)) > height * 0.55)
        return '\n'
    const gap = dx * Math.cos(angle) + dy * Math.sin(angle) - previous.width
    return gap > height * 0.13 || gap < -height ? ' ' : ''
}

function fold(source: string, positions?: number[]): string {
    let value = ''
    let offset = 0
    let space = false
    for (const char of source) {
        const whitespace = /\s/u.test(char)
        const folded = whitespace
            ? space
                ? ''
                : ' '
            : char.normalize('NFKC').toLowerCase().replaceAll('ß', 'ss')
        space = whitespace
        value += folded
        if (positions)
            for (let i = 0; i < folded.length; i++) positions.push(offset)
        offset += char.length
    }
    return value
}

export const searchTerm = (query: string): string => fold(query.trim())

// Offsets refer to the unmodified runs. This preserves copy/paste when
// normalization expands a ligature or collapses a line break.
export function findMatches(
    runs: readonly PdfTextRun[],
    page: number,
    term: string,
    limit: number,
): PdfSearchMatch[] {
    if (!term || !runs.length || limit <= 0) return []
    let source = ''
    const starts = runs.map((run, i) => {
        source += runSeparator(runs[i - 1], run)
        const start = source.length
        source += run.text
        return start
    })
    const positions: number[] = []
    const text = fold(source, positions)
    const result: PdfSearchMatch[] = []
    let cursor = 0
    let row = 0
    while (result.length < limit) {
        const found = text.indexOf(term, cursor)
        if (found === -1) break
        const first = positions[found]!
        cursor = found + term.length
        const last = positions[cursor - 1]!
        while (positions[cursor] === last) cursor++
        const end = positions[cursor] ?? source.length
        while (row + 1 < starts.length && starts[row + 1]! <= first) row++
        const firstRun = row
        const run = runs[row]!
        const start = first - starts[row]!
        while (row + 1 < starts.length && starts[row + 1]! <= last) row++
        const distance = (run.width * start) / run.text.length
        const angle = ((run.angle ?? 0) * Math.PI) / 180
        result.push({
            page,
            firstRun,
            lastRun: row,
            start,
            end: Math.min(runs[row]!.text.length, end - starts[row]!),
            x: run.x + distance * Math.cos(angle),
            y: run.y + distance * Math.sin(angle),
        })
    }
    return result
}
