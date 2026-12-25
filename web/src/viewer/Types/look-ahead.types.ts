export type LookAheadKind = 'catalog' | 'first' | 'node' | 'content'

/** An object to look at, and what it is to the first page. */
export interface LookAhead {
    readonly id: number
    readonly kind: LookAheadKind
}
