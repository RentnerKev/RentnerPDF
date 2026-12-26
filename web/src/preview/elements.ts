// Finds what a click on a page means and names it for screen readers.
import type {
    PdfPageBox,
    PdfPageContent,
} from '../viewer/Types/viewer.types.ts'
import { invert } from './matrix.ts'
import type { PageElement } from './Types/draw-list.types.ts'

const MAX_LABEL = 80

function contains(
    { x, y, width, height }: PdfPageBox,
    left: number,
    top: number,
): boolean {
    return left >= x && left <= x + width && top >= y && top <= y + height
}

/** The box of a turned element also has places beside the element. */
function covers(element: PageElement, left: number, top: number): boolean {
    if (!contains(element, left, top)) return false
    const inverse = element.shape && invert(element.shape)
    if (inverse === undefined) return true
    const { a, b, c, d, e, f } = inverse
    return contains(
        { x: 0, y: 0, width: 1, height: 1 },
        a * left + c * top + e,
        b * left + d * top + f,
    )
}

/** The innermost element at a point: the last one in paint order. */
export function elementAt(
    elements: readonly PageElement[],
    x: number,
    y: number,
): PageElement | undefined {
    return elements.findLast((element) => covers(element, x, y))
}

/** The start of the element's text, or else its `id` or `unnamed`. */
export function elementLabel(
    element: PageElement,
    { text }: PdfPageContent,
    unnamed: string,
): string {
    let label = ''
    for (const run of text) {
        const angle = ((run.angle ?? 0) * Math.PI) / 180
        const [cos, sin] = [Math.cos(angle) / 2, Math.sin(angle) / 2]
        const isInside = covers(
            element,
            run.x + run.width * cos - run.height * sin,
            run.y + run.width * sin + run.height * cos,
        )
        if (!isInside) continue
        label += label === '' ? run.text : ` ${run.text}`
        if (label.length > MAX_LABEL) return `${label.slice(0, MAX_LABEL)}…`
    }
    return label.trim() === '' ? (element.id ?? unnamed) : label
}
