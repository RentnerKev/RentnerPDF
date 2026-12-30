// What the first page of a PDF needs, read from the text of its objects. It
// only decides which bytes to request ahead of the engine, which still
// resolves every object itself and asks for what this misses.
import type { LookAhead, LookAheadKind } from './Types/look-ahead.types.ts'

/** Entries that lead away from what a page shows or that load on demand. */
const besides = new Set([
    'AA',
    'AF',
    'Annots',
    'B',
    'Kids',
    'Metadata',
    'Parent',
    'PieceInfo',
    'Thumb',
])

/** Entries whose object is a stream that does not lead any further. */
const streams = new Set([
    'CIDSet',
    'CIDToGIDMap',
    'Contents',
    'FontFile',
    'FontFile2',
    'FontFile3',
    'ToUnicode',
])

/** Names, the ends of dictionaries and arrays, and references. */
const tokens =
    /\/([^\s/<>[\](){}%]+)|(<<|\[)|(>>|\])|(\d{1,10})\s{1,4}\d{1,5}\s{1,4}R\b/g

/** The entry of the catalog for how the file opens, as an object of its own. */
const openAction = /\/OpenAction\s{1,4}(\d{1,10})\s{1,4}\d{1,5}\s{1,4}R\b/

/** The objects that the entries of a dictionary refer to, if `isWanted`. */
function references(
    text: string,
    isWanted: (name: string) => boolean,
): { id: number; name: string }[] {
    const found: { id: number; name: string }[] = []
    let name = ''
    // How deep the text is inside an entry that is not wanted.
    let depth = 0
    for (const [, entry, opens, closes, id] of text.matchAll(tokens)) {
        if (entry !== undefined) name = entry
        else if (opens) {
            if (depth > 0 || (name !== '' && !isWanted(name))) depth++
        } else if (closes) {
            if (depth > 0) depth--
        } else if (depth === 0 && isWanted(name))
            found.push({ id: Number(id), name })
    }
    return found
}

/**
 * What `text`, the dictionary of an object, needs next. The engine reads all
 * nodes of the page tree for the sizes of the pages, and the content of a
 * page only to draw it.
 */
export function lookAhead(kind: LookAheadKind, text: string): LookAhead[] {
    const next: LookAhead[] = []
    if (kind === 'catalog') {
        for (const { id } of references(text, (name) => name === 'Pages'))
            next.push({ id, kind: 'first' })
        // An array names the page itself, which the page tree leads to.
        const [, action] = openAction.exec(text) ?? []
        if (action !== undefined)
            next.push({ id: Number(action), kind: 'below' })
        return next
    }
    if (kind === 'below') return next
    const isParent = kind !== 'content' && text.includes('/Kids')
    if (isParent)
        for (const [i, { id }] of references(
            text,
            (name) => name === 'Kids',
        ).entries())
            next.push({
                id,
                kind:
                    (kind === 'first' && (['first', 'second'] as const)[i]) ||
                    'node',
            })
    if (kind === 'second' && !isParent)
        for (const { id } of references(text, (name) => name === 'Contents'))
            next.push({ id, kind: 'below', isStream: true })
    // Pages inherit resources from the nodes above them.
    if (kind === 'first' || kind === 'content')
        for (const { id, name } of references(
            text,
            (entry) => !besides.has(entry),
        ))
            next.push({ id, kind: 'content', isStream: streams.has(name) })
    return next
}
