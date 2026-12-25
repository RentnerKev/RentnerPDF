import type {
    PdfAnnotation,
    PdfHighlight,
    PdfTextBox,
    PdfTextRun,
} from '../../../viewer/core.ts'
import type { ViewerAnnotationTools } from './Types/viewer.types.ts'
import { isRightToLeft, runSeparator } from './viewer-search.ts'
import type { PdfSearchMatch } from './viewer-search.ts'

/** The color of the marks in the exported file. */
export const markColor = 'rgb(255 222 77)'
/** Width and height of a comment in the exported file, in points. */
export const commentSize = 20

/** What an app or the reader added, with a name that stays the same. */
export interface ViewerAnnotation {
    readonly id: number
    readonly annotation: PdfAnnotation
}

/** An area on the screen. */
export interface ScreenRect {
    readonly left: number
    readonly top: number
    readonly right: number
    readonly bottom: number
}

/** Part of a text run on the screen, next to all of the run. */
export interface SelectedRun {
    readonly index: number
    readonly text: string
    readonly part: ScreenRect
    readonly whole: ScreenRect
}

/** The selected text of one page. */
export interface SelectedPage {
    readonly pageIndex: number
    readonly runs: readonly SelectedRun[]
}

/** The boxes of some text and the text itself. */
export type TextMark = Pick<PdfHighlight, 'boxes' | 'text'>

function direction(angle = 0) {
    const radians = (angle * Math.PI) / 180
    return [Math.cos(radians), Math.sin(radians)] as const
}

/** The part of a box from `start` on, both as shares of its width. */
function cutBox(box: PdfTextBox, start: number, share: number): PdfTextBox {
    const [cos, sin] = direction(box.angle)
    const offset = box.width * Math.min(1, Math.max(0, start))
    return {
        x: box.x + offset * cos,
        y: box.y + offset * sin,
        width: box.width * Math.min(1, share),
        height: box.height,
        ...(box.angle && { angle: box.angle }),
    }
}

/** One box for two on the same line, unless there is a gap between them. */
function joinBoxes(a: PdfTextBox, b: PdfTextBox): PdfTextBox | undefined {
    if ((a.angle ?? 0) !== (b.angle ?? 0)) return undefined
    const [cos, sin] = direction(a.angle)
    const dx = b.x - a.x
    const dy = b.y - a.y
    // Where the second box starts along the line of the first, and below it.
    const along = dx * cos + dy * sin
    const below = dy * cos - dx * sin
    const height = Math.min(a.height, b.height)
    const gap = Math.max(along - a.width, -along - b.width)
    const overlap = Math.min(a.height, below + b.height) - Math.max(0, below)
    if (gap > height || overlap < height / 2) return undefined
    const left = Math.min(0, along)
    const top = Math.min(0, below)
    return {
        ...a,
        x: a.x + left * cos - top * sin,
        y: a.y + left * sin + top * cos,
        width: Math.max(a.width, along + b.width) - left,
        height: Math.max(a.height, below + b.height) - top,
    }
}

/** Joins the parts of runs into one box per line. */
function markRuns(
    runs: readonly PdfTextRun[],
    parts: readonly {
        readonly index: number
        readonly box: PdfTextBox
        readonly text: string
    }[],
): TextMark {
    const boxes: PdfTextBox[] = []
    let text = ''
    let previous: PdfTextRun | undefined
    for (const part of parts) {
        const run = runs[part.index]!
        text += runSeparator(previous, run) + part.text
        previous = run
        const last = boxes.at(-1)
        const joined = last && joinBoxes(last, part.box)
        if (joined) boxes[boxes.length - 1] = joined
        else boxes.push(part.box)
    }
    return { boxes, text: text.replace(/\s+/gu, ' ').trim() }
}

/** The boxes of selected text. `rotation` is the one of the viewer. */
export function markSelection(
    runs: readonly PdfTextRun[],
    selected: readonly SelectedRun[],
    rotation: number,
): TextMark {
    const parts = selected.flatMap(({ index, text, part, whole }) => {
        const run = runs[index]
        if (!run || !text.trim()) return []
        const angle = rotation + (run.angle ?? 0)
        const turn = ((Math.round(angle / 90) % 4) + 4) % 4
        const isUpright = turn % 2 === 1
        const size = isUpright
            ? whole.bottom - whole.top
            : whole.right - whole.left
        const length = isUpright
            ? part.bottom - part.top
            : part.right - part.left
        if (!(size > 0 && length > 0)) return []
        const start = [
            part.left - whole.left,
            part.top - whole.top,
            whole.right - part.right,
            whole.bottom - part.bottom,
        ][turn]!
        return [{ index, text, box: cutBox(run, start / size, length / size) }]
    })
    return markRuns(runs, parts)
}

/** The boxes of a search match, with letters of equal width in a run. */
export function markMatch(
    runs: readonly PdfTextRun[],
    {
        firstRun,
        lastRun,
        start,
        end,
    }: Pick<PdfSearchMatch, 'firstRun' | 'lastRun' | 'start' | 'end'>,
): TextMark {
    const parts = []
    for (let index = firstRun; index <= lastRun; index++) {
        const run = runs[index]
        if (!run) break
        const { length } = run.text
        const from = index === firstRun ? start : 0
        const to = index === lastRun ? end : length
        if (to <= from) continue
        const left = isRightToLeft(run.text) ? length - to : from
        parts.push({
            index,
            text: run.text.slice(from, to),
            box: cutBox(run, left / length, (to - from) / length),
        })
    }
    return markRuns(runs, parts)
}

/** Keeps a comment on its page. */
export function placeComment(
    x: number,
    y: number,
    size: { readonly width: number; readonly height: number },
): { readonly x: number; readonly y: number } {
    return {
        x: Math.max(0, Math.min(size.width - commentSize, x)),
        y: Math.max(0, Math.min(size.height - commentSize, y)),
    }
}

function topOf({ annotation }: ViewerAnnotation) {
    return annotation.type === 'comment' ? annotation.y : annotation.boxes[0]!.y
}

/** The annotations in the order of the pages, from top to bottom. */
export function sortAnnotations(
    items: readonly ViewerAnnotation[],
): ViewerAnnotation[] {
    return items.toSorted(
        (a, b) =>
            a.annotation.pageIndex - b.annotation.pageIndex ||
            topOf(a) - topOf(b),
    )
}

// The package also typechecks without the DOM library.
interface DomNode {
    contains(node: unknown): boolean
}

interface DomLayer {
    readonly children: ArrayLike<DomNode>
    closest(selector: string): { getAttribute(name: string): string } | null
}

interface DomRange {
    readonly startContainer: unknown
    readonly startOffset: number
    readonly endContainer: unknown
    readonly endOffset: number
    intersectsNode(node: unknown): boolean
    cloneRange(): DomRange
    selectNodeContents(node: unknown): void
    setStart(node: unknown, offset: number): void
    setEnd(node: unknown, offset: number): void
    getBoundingClientRect(): ScreenRect
    toString(): string
}

interface DomSelection {
    readonly isCollapsed: boolean
    readonly rangeCount: number
    getRangeAt(index: number): DomRange
    removeAllRanges(): void
}

/** Takes the selection of the text on the pages, and ends it. */
function takeSelection(viewer: unknown): SelectedPage[] {
    const selection = (
        globalThis as { getSelection?(): DomSelection | null }
    ).getSelection?.()
    if (!viewer || !selection || selection.isCollapsed || !selection.rangeCount)
        return []
    const range = selection.getRangeAt(0)
    const layers = (
        viewer as { querySelectorAll(selector: string): ArrayLike<DomLayer> }
    ).querySelectorAll('[data-text-layer]')
    const pages = Array.from(layers).flatMap((layer) => {
        if (!range.intersectsNode(layer)) return []
        const runs = Array.from(layer.children).flatMap((node, index) => {
            if (!range.intersectsNode(node)) return []
            const part = range.cloneRange()
            part.selectNodeContents(node)
            const whole = part.getBoundingClientRect()
            if (node.contains(range.startContainer))
                part.setStart(range.startContainer, range.startOffset)
            if (node.contains(range.endContainer))
                part.setEnd(range.endContainer, range.endOffset)
            const text = part.toString()
            return text
                ? [{ index, text, whole, part: part.getBoundingClientRect() }]
                : []
        })
        const page = layer.closest('[data-page-number]')
        return page && runs.length
            ? [
                  {
                      pageIndex:
                          Number(page.getAttribute('data-page-number')) - 1,
                      runs,
                  },
              ]
            : []
    })
    if (pages.length) selection.removeAllRanges()
    return pages
}

/** Reads the selection at once, before anything can end it. */
export async function readMarks({
    pdf,
    viewer,
    rotation,
    match,
}: Parameters<ViewerAnnotationTools['readMarks']>[0]): Promise<PdfHighlight[]> {
    const wanted: (readonly [
        pageIndex: number,
        mark: (runs: readonly PdfTextRun[]) => TextMark,
    ])[] = takeSelection(viewer).map(({ pageIndex, runs }) => [
        pageIndex,
        (text) => markSelection(text, runs, rotation),
    ])
    if (!wanted.length && match)
        wanted.push([match.page, (text) => markMatch(text, match)])
    const marks = await Promise.all(
        wanted.map(async ([pageIndex, mark]): Promise<PdfHighlight> => {
            const content = await pdf.getPageContent(pageIndex)
            const { boxes, text } = mark(content.text)
            return { type: 'highlight', pageIndex, boxes, text }
        }),
    )
    return marks.filter(({ boxes }) => boxes.length)
}
