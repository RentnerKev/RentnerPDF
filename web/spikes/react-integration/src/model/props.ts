import type { Style } from './style.ts'
import type { TableColumn } from './table.ts'

/**
 * Component props shared by the own JSX runtime and the React components.
 * `TNode` is the runtime's node type (`PdfNode` or `ReactNode`); every other
 * prop is identical, so switching paths is an import change.
 */
export interface BoxProps {
    readonly className?: string
    readonly style?: Style
    readonly id?: string
}

export type Role = 'h1' | 'h2' | 'h3' | 'h4' | 'h5' | 'h6' | 'p' | 'figure'

export type PageSize = 'A4' | 'A5' | 'Letter' | 'Legal'

export interface DocumentProps<TNode> {
    readonly title?: string
    readonly lang?: string
    readonly author?: string
    readonly children?: TNode
}

export interface PageProps<TNode> extends BoxProps {
    readonly size?: PageSize
    readonly orientation?: 'portrait' | 'landscape'
    readonly header?: TNode
    readonly footer?: TNode
    readonly children?: TNode
}

export interface ViewProps<TNode> extends BoxProps {
    readonly role?: Role
    readonly children?: TNode
}

export interface TextProps<TNode> extends BoxProps {
    readonly role?: Role
    readonly children?: TNode
}

export interface SpanProps<TNode> extends BoxProps {
    readonly children?: TNode
}

export interface ImageProps extends BoxProps {
    /** Image bytes; they travel through the per-render registry, never markup. */
    readonly src: Uint8Array
    readonly alt?: string
}

export interface TableProps<TNode, TRow extends object> extends BoxProps {
    readonly columns: readonly TableColumn<TRow>[]
    /** Data-driven rows; encoded once and sent through the registry. */
    readonly data?: readonly TRow[]
    readonly repeatHeader?: boolean
    /** Element-based rows (`Row`/`Cell`). */
    readonly children?: TNode
}

export interface RowProps<TNode> extends BoxProps {
    readonly header?: boolean
    readonly children?: TNode
}

export interface CellProps<TNode> extends BoxProps {
    readonly colSpan?: number
    readonly children?: TNode
}

/** Placeholders take no props. */
export type PlaceholderProps = Readonly<Record<never, never>>
