import type {
    PageRotation,
    PageSelection,
} from '../../../engine/Types/page-export.types.ts'
import type {
    PageArrangement,
    PickedFile,
    ViewerExportParts,
    ViewerFile,
} from './Types/viewer.types.ts'
import type {
    ViewerMessage,
    ViewerText,
} from './Types/viewer-language.types.ts'
import { rotateViewerPage } from './viewer-layout.ts'

/** The pages in their original order, with none selected. */
export function arrangePages(pageCount: number): PageArrangement {
    return {
        order: Array.from({ length: pageCount }, (_, page) => page),
        rotations: new Map(),
        selected: new Set(),
        files: [{ id: 0 }],
    }
}

export function focusPage(
    pages: PageArrangement,
    page: number,
): PageArrangement {
    return { ...pages, active: page, anchor: page }
}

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
export function toggleAllPages(pages: PageArrangement): PageArrangement {
    return {
        ...pages,
        selected: new Set(
            pages.selected.size === pages.order.length ? [] : pages.order,
        ),
    }
}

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

export function pageRotation(
    pages: PageArrangement,
    page: number,
): PageRotation {
    return pages.rotations.get(page) ?? 0
}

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

export function fileLabel({ file }: ViewerFile, text: ViewerText): string {
    return file?.name ?? text('thisDocument', 'This document')
}

/** Appends PDFs to the new file. */
export function addFiles(
    pages: PageArrangement,
    added: readonly PickedFile[],
): PageArrangement {
    const next = Math.max(...pages.files.map(({ id }) => id)) + 1
    const files = added.map((file, index) => ({ id: next + index, file }))
    return { ...pages, files: [...pages.files, ...files] }
}

export function removeFile(
    pages: PageArrangement,
    id: number,
): PageArrangement {
    return {
        ...pages,
        files: pages.files.filter((file) => file.id !== id),
    }
}

/** Moves a PDF one place; the one at the end stays there. */
export function moveFile(
    pages: PageArrangement,
    id: number,
    step: -1 | 1,
): PageArrangement {
    const files = [...pages.files]
    const from = files.findIndex((file) => file.id === id)
    const moved = files[from]
    const neighbor = files[from + step]
    if (!moved || !neighbor) return pages
    files[from] = neighbor
    files[from + step] = moved
    return { ...pages, files }
}

function pdfs(files: readonly ViewerFile[]): PickedFile[] {
    return files.flatMap(({ file }) => file ?? [])
}

export function exportParts(pages: PageArrangement): ViewerExportParts {
    const { files } = pages
    const open = files.findIndex(({ file }) => !file)
    return {
        pages: exportedPages(pages),
        before: pdfs(files.slice(0, open)),
        after: pdfs(files.slice(open + 1)),
    }
}

/** Names the PDF that kept an export from being written. */
export function describeExportError(
    error: unknown,
    { files }: PageArrangement,
): ViewerMessage {
    const { code, path } = Object(error) as { code?: unknown; path?: unknown }
    if (files.length > 1) {
        if (code === 'LIMIT_EXCEEDED')
            return (text) =>
                text('mergeTooLarge', 'The PDFs are too large to merge.')
        const position = /^sources\[(\d+)\]/.exec(String(path))?.[1]
        const file = files[Number(position)]
        if (code === 'UNSUPPORTED_PDF' && file)
            return (text) => {
                const name = fileLabel(file, text)
                return text(
                    'mergeDamaged',
                    `${name} is damaged or encrypted and cannot be merged.`,
                    name,
                )
            }
    }
    return (text) => text('exportFailed', 'Could not export the pages.')
}
