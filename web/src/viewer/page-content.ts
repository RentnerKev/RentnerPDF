// Text, links, form fields and bookmarks can be shared across zoom levels,
// selection and search. They stay immutable, also in the public canvas API.
import type { PdfOutlineItem, PdfPageContent } from './Types/viewer.types.ts'

const freeze = Object.freeze

function freezeList<T>(items: readonly T[]): readonly T[] {
    for (const item of items) freeze(item)
    return freeze(items)
}

export function freezeOutline(
    items: readonly PdfOutlineItem[],
): readonly PdfOutlineItem[] {
    for (const item of items) {
        freezeOutline(item.children)
        freeze(item)
    }
    return freeze(items)
}

export function freezeContent(content: PdfPageContent): PdfPageContent {
    freezeList(content.text)
    freezeList(content.links)
    for (const field of content.fields) {
        if (field.options) freezeList(field.options)
        freeze(field)
    }
    freeze(content.fields)
    if (content.comments) freezeList(content.comments)
    return freeze(content)
}

/** About how many bytes the content takes in a cache. */
export function contentSize(content: PdfPageContent): number {
    let size = 64 + (content.text.length + content.links.length) * 128
    for (const run of content.text) size += 2 * run.text.length
    for (const link of content.links)
        if ('href' in link) size += 2 * link.href.length
    for (const comment of content.comments ?? [])
        size += 128 + 2 * comment.text.length
    for (const field of content.fields) {
        size +=
            256 +
            2 *
                (field.name.length +
                    field.value.length +
                    (field.label?.length ?? 0) +
                    (field.exportValue?.length ?? 0))
        for (const item of field.options ?? [])
            size += 64 + 2 * (item.label.length + item.value.length)
    }
    return size
}
