import type {
    PageRotation,
    PageSelection,
} from '../engine/Types/page-export.ts'
import type { PageArrangement } from './Types/viewer.ts'
import { rotateViewerPage } from './viewer-layout.ts'

/** The pages in their original order, with none selected. */
export const arrangePages = (pageCount: number): PageArrangement => ({
    order: Array.from({ length: pageCount }, (_, page) => page),
    rotations: new Map(),
    selected: new Set(),
})

export const focusPage = (
    pages: PageArrangement,
    page: number,
): PageArrangement => ({ ...pages, active: page, anchor: page })

export function togglePage(
    pages: PageArrangement,
    page: number,
): PageArrangement {
    const selected = new Set(pages.selected)
    if (!selected.delete(page)) selected.add(page)
    return { ...focusPage(pages, page), selected }
}

/** Adds every page from where the range starts to `page`. */
export function selectPageRange(
    pages: PageArrangement,
    start: number,
    page: number,
): PageArrangement {
    const { anchor = start, order } = pages
    const from = order.indexOf(anchor)
    const to = order.indexOf(page)
    const range = order.slice(Math.min(from, to), Math.max(from, to) + 1)
    return {
        ...pages,
        selected: new Set([...pages.selected, ...range]),
        active: page,
        anchor,
    }
}

/** Selects every page, or none when all of them are. */
export const toggleAllPages = (pages: PageArrangement): PageArrangement => ({
    ...pages,
    selected: new Set(
        pages.selected.size === pages.order.length ? [] : pages.order,
    ),
})

/** Moves the selected pages one place; the ones at the end stay there. */
export function movePages(
    pages: PageArrangement,
    step: -1 | 1,
): PageArrangement {
    const order = [...pages.order]
    const last = order.length - 1
    for (let i = 1; i <= last; i++) {
        const from = step === -1 ? i : last - i
        const to = from + step
        const page = order[from]!
        const neighbor = order[to]!
        if (!pages.selected.has(page) || pages.selected.has(neighbor)) continue
        order[to] = page
        order[from] = neighbor
    }
    return { ...pages, order }
}

export const pageRotation = (
    pages: PageArrangement,
    page: number,
): PageRotation => pages.rotations.get(page) ?? 0

/** Turns the selected pages clockwise by 90 degrees. */
export function rotatePages(pages: PageArrangement): PageArrangement {
    const rotations = new Map(pages.rotations)
    for (const page of pages.selected)
        rotations.set(page, rotateViewerPage(pageRotation(pages, page)))
    return { ...pages, rotations }
}

/** What to export: the selected pages, or all of them without a selection. */
export function exportedPages(pages: PageArrangement): PageSelection[] {
    const { order, selected } = pages
    const exported = selected.size
        ? order.filter((page) => selected.has(page))
        : order
    return exported.map((page) => {
        const rotate = pageRotation(pages, page)
        return rotate ? { pageIndex: page, rotate } : page
    })
}
