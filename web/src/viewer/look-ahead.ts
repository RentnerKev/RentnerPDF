// What the first page of a PDF needs, read from the text of its objects. It
// only decides which bytes to request ahead of the engine, which still
// resolves every object itself and asks for what this misses.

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

/** Names, the ends of dictionaries and arrays, and references. */
const tokens =
    /\/([^\s/<>[\](){}%]+)|(<<|\[)|(>>|\])|(\d{1,10})\s{1,4}\d{1,5}\s{1,4}R\b/g

/** The objects that the entries of a dictionary refer to, if `isWanted`. */
function references(
    text: string,
    isWanted: (name: string) => boolean,
): number[] {
    const ids: number[] = []
    let name = ''
    // How deep the text is inside an entry that is not wanted.
    let depth = 0
    for (const [, entry, opens, closes, id] of text.matchAll(tokens)) {
        if (entry !== undefined) name = entry
        else if (opens) {
            if (depth > 0 || (name !== '' && !isWanted(name))) depth++
        } else if (closes) {
            if (depth > 0) depth--
        } else if (depth === 0 && isWanted(name)) ids.push(Number(id))
    }
    return ids
}

type Kind = 'catalog' | 'first' | 'node' | 'content'

/** An object to look at, and what it is to the first page. */
export interface LookAhead {
    readonly id: number
    readonly kind: Kind
}

/**
 * What `text`, the dictionary of an object, needs next. The engine reads all
 * nodes of the page tree for the sizes of the pages, and the content of a
 * page only to draw it. The first child of a `first` node is one as well.
 */
export function lookAhead(kind: Kind, text: string): LookAhead[] {
    if (kind === 'catalog')
        return references(text, (name) => name === 'Pages').map((id) => ({
            id,
            kind: 'first',
        }))
    const next: LookAhead[] = []
    if (kind !== 'content' && text.includes('/Kids'))
        for (const [i, id] of references(
            text,
            (name) => name === 'Kids',
        ).entries())
            next.push({ id, kind: i === 0 ? kind : 'node' })
    // Pages inherit resources from the nodes above them.
    if (kind !== 'node')
        for (const id of references(text, (name) => !besides.has(name)))
            next.push({ id, kind: 'content' })
    return next
}
