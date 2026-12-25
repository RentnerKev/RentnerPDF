// Finds what a click on a page means and names it for screen readers.
import type {
    PdfPageBox,
    PdfPageContent,
} from '../viewer/Types/viewer.types.ts'
import type { PageElement } from './Types/draw-list.types.ts'

const MAX_LABEL = 80

function contains(
    { x, y, width, height }: PdfPageBox,
    left: number,
    top: number,
): boolean {
    return left >= x && left <= x + width && top >= y && top <= y + height
}

/** The innermost element at a point: the last one in paint order. */
export function elementAt(
    elements: readonly PageElement[],
    x: number,
    y: number,
): PageElement | undefined {
    return elements.findLast((element) => contains(element, x, y))
}

/** The start of the element's text, or else its `id` or `unnamed`. */
export function elementLabel(
    element: PageElement,
    { text }: PdfPageContent,
    unnamed: string,
): string {
    let label = ''
    for (const run of text) {
        const isInside = contains(
            element,
            run.x + run.width / 2,
            run.y + run.height / 2,
        )
        if (!isInside) continue
        label += label === '' ? run.text : ` ${run.text}`
        if (label.length > MAX_LABEL) return `${label.slice(0, MAX_LABEL)}…`
    }
    return label.trim() === '' ? (element.id ?? unnamed) : label
}
