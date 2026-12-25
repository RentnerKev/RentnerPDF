// The German language with marks around each text, and what a page shows
// without them: texts that did not come from the language.
import type { PdfViewerLanguage } from '../../react.ts'
import { viewerGerman } from '../../react.ts'
import type { HostElement } from './client-root.ts'

function mark(text: string) {
    return `⟦${text}⟧`
}

type Entry = PdfViewerLanguage[keyof PdfViewerLanguage]

function markEntry(entry: Entry): unknown {
    if (typeof entry === 'string') return mark(entry)
    if (typeof entry === 'function')
        return (...values: never[]) =>
            mark((entry as (...values: never[]) => string)(...values))
    // Names by code; a unit has one for each plural form.
    return Object.fromEntries(
        Object.entries<Entry>(entry ?? {}).map(([code, name]) => [
            code,
            markEntry(name),
        ]),
    )
}

export const markedGerman = {
    ...Object.fromEntries(
        Object.entries(viewerGerman).map(([key, entry]) => [
            key,
            markEntry(entry),
        ]),
    ),
    locale: viewerGerman.locale,
} as PdfViewerLanguage

/** What stays of a text without the marked parts, which can be nested. */
function rest(text: string): string {
    const shorter = text.replaceAll(/⟦[^⟦⟧]*⟧/g, '')
    return shorter === text ? text : rest(shorter)
}

const named = ['aria-label', 'title', 'placeholder', 'alt', 'aria-description']

/**
 * The words below an element that have no marks: in its texts and in the
 * attributes that a person sees or hears. The text and the links of the PDF
 * are left out.
 */
export function unmarkedTexts(element: HostElement): string[] {
    if (
        element.tagName === 'STYLE' ||
        element.getAttribute('data-text-layer') !== undefined
    )
        return []
    // An element shows its texts in one line, also around other elements.
    const own = element.childNodes
        .map((node) => (node.nodeType === 3 ? node.textContent : ' '))
        .join('')
    return [own, ...named.map((name) => element.getAttribute(name) ?? '')]
        .map((text) => rest(text).trim())
        .filter((text) => /\p{L}/u.test(text) && !/^https?:/.test(text))
        .concat(element.children.flatMap(unmarkedTexts))
}
