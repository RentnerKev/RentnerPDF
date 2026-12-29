/**
 * `first` and `second` are pages or the nodes of the page tree in their place,
 * and `node` is any other. `content` belongs to the first page. `below` is
 * the content of the second one, which often shows below the first.
 */
export type LookAheadKind =
    'catalog' | 'first' | 'second' | 'node' | 'content' | 'below'

/** An object to look at, and what it is to the first page. */
export interface LookAhead {
    readonly id: number
    readonly kind: LookAheadKind
    /** It names no further object, so that its neighbors are not needed. */
    readonly isStream?: boolean
}
