import type { PdfTextRun } from '../../../viewer/core.ts'

export interface PdfSearchMatch {
    readonly page: number
    readonly firstRun: number
    readonly lastRun: number
    readonly start: number
    readonly end: number
    readonly x: number
    readonly y: number
}

interface FoldedPage {
    readonly len: number
    readonly starts: readonly number[]
    readonly pos: readonly number[]
    readonly text: string
}

const endSpace = /\s$/u
const startSpace = /^\s/u
const spaceChar = /\s/u
const marks = /\p{M}+/uy
const rtlRun = /^[^\p{L}]*(?=\p{L})(?:\p{Script=Arabic}|\p{Script=Hebrew})/u
export function isRightToLeft(text: string): boolean {
    return rtlRun.test(text)
}
const foldedCache = /* @__PURE__ */ new WeakMap<
    readonly PdfTextRun[],
    FoldedPage
>()

// Split words are common in PDFs (font changes, kerning and individual
// positioning operators). Keep adjacent fragments together and make real
// gaps and line breaks searchable as a single space.
export function runSeparator(
    previous: PdfTextRun | undefined,
    run: PdfTextRun,
): string {
    if (!previous || endSpace.test(previous.text) || startSpace.test(run.text))
        return ''
    const dx = run.x - previous.x
    const dy = run.y - previous.y
    const height = Math.min(previous.height, run.height)
    const angle = ((previous.angle ?? 0) * Math.PI) / 180
    const cos = angle ? Math.cos(angle) : 1
    const sin = angle ? Math.sin(angle) : 0
    if (Math.abs(dy * cos - dx * sin) > height * 0.55) return '\n'
    const along = dx * cos + dy * sin
    const rtl =
        along < 0 && isRightToLeft(previous.text) && isRightToLeft(run.text)
    const gap = rtl ? -along - run.width : along - previous.width
    return gap > height * 0.13 || gap < -height ? ' ' : ''
}

function fold(source: string, pos?: number[]): string {
    let value = ''
    let space = false
    for (let i = 0; i < source.length;) {
        const code = source.charCodeAt(i)
        // Normalize combining marks with their base, even across a run boundary.
        let next = i + (source.codePointAt(i)! > 0xffff ? 2 : 1)
        if (source.charCodeAt(next) >= 0x300) {
            marks.lastIndex = next
            if (marks.test(source)) next = marks.lastIndex
        }
        if (code < 128 && next === i + 1) {
            const ws = code === 32 || (code >= 9 && code <= 13)
            if (!ws || !space) {
                value += ws
                    ? ' '
                    : code >= 65 && code <= 90
                      ? String.fromCharCode(code | 32)
                      : source[i]!
                pos?.push(i)
            }
            space = ws
            i++
            continue
        }
        const char = source.slice(i, next)
        const ws = spaceChar.test(char)
        const folded = ws
            ? space
                ? ''
                : ' '
            : char
                  .normalize('NFKC')
                  .toLowerCase()
                  .replaceAll('ß', 'ss')
                  .replaceAll('ς', 'σ')
        space = ws
        value += folded
        if (pos) for (let j = 0; j < folded.length; j++) pos.push(i)
        i = next
    }
    return value
}

export function searchTerm(query: string): string {
    return fold(query.trim())
}

// Offsets refer to the unmodified runs. This preserves copy/paste when
// normalization expands a ligature or collapses a line break.
export function findMatches(
    runs: readonly PdfTextRun[],
    page: number,
    term: string,
    limit: number,
): PdfSearchMatch[] {
    if (!term || !runs.length || limit <= 0) return []
    let entry = foldedCache.get(runs)
    if (!entry) {
        let source = ''
        const starts = runs.map((run, i) => {
            source += runSeparator(runs[i - 1], run)
            const start = source.length
            source += run.text
            return start
        })
        const pos: number[] = []
        entry = { len: source.length, starts, pos, text: fold(source, pos) }
        foldedCache.set(runs, entry)
    }
    const { len, starts, pos, text } = entry
    const result: PdfSearchMatch[] = []
    let cursor = 0
    let row = 0
    while (result.length < limit) {
        const found = text.indexOf(term, cursor)
        if (found === -1) break
        const first = pos[found]!
        cursor = found + term.length
        const last = pos[cursor - 1]!
        while (pos[cursor] === last) cursor++
        const end = pos[cursor] ?? len
        while (row + 1 < starts.length && starts[row + 1]! <= first) row++
        const firstRun = row
        const run = runs[row]!
        const start = first - starts[row]!
        while (row + 1 < starts.length && starts[row + 1]! < end) row++
        const offset = isRightToLeft(run.text)
            ? run.text.length - start - 0.5
            : start
        const distance = (run.width * offset) / run.text.length
        const angle = ((run.angle ?? 0) * Math.PI) / 180
        result.push({
            page,
            firstRun,
            lastRun: row,
            start,
            end: Math.min(runs[row]!.text.length, end - starts[row]!),
            x: run.x + (angle ? distance * Math.cos(angle) : distance),
            y: run.y + (angle ? distance * Math.sin(angle) : 0),
        })
    }
    return result
}
