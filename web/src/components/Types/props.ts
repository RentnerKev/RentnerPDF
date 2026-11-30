// Component props shared by the own JSX runtime and, from Phase 3, the React
// components (`@rentnerkev/pdf/react`). `TNode` is the runtime's node type
// (`PdfNode` or `ReactNode`); all other props are identical, so switching
// between the paths is an import change. The `…Attributes` types are the
// props without children; the factories take them.
import type { Orientation, PageSize, Style } from '../../ir/ir.generated.ts'

/** Styling shared by pages, views and text. */
export interface BoxAttributes {
    /** Tailwind CSS v4 utility classes, for example `flex gap-4`. */
    readonly className?: string
    /** Typed style properties; they win over `className` like inline styles. */
    readonly style?: Style
}

/** Document metadata. */
export interface DocumentAttributes {
    readonly title?: string
    readonly author?: string
    readonly subject?: string
    readonly keywords?: readonly string[]
    /** Natural language of the document as a BCP 47 tag, for example `de-DE`. */
    readonly lang?: string
}

export interface PageAttributes extends BoxAttributes {
    /** `A3`, `A4`, `A5`, `Letter`, `Legal` or `{ width, height }` in points. */
    readonly size?: PageSize
    readonly orientation?: Orientation
}

export interface ViewAttributes extends BoxAttributes {
    /** Structure role for tagged PDF, for example `section` (used from Phase 5). */
    readonly role?: string
    /** Language of this subtree as a BCP 47 tag. */
    readonly lang?: string
}

export interface TextAttributes extends BoxAttributes {
    /** Structure role for tagged PDF, for example `h1` or `p` (used from Phase 5). */
    readonly role?: string
    /** Language of this text as a BCP 47 tag. */
    readonly lang?: string
    /** Replacement text for assistive technology. */
    readonly alt?: string
}

/** Content of a `text()` node; numbers are converted with `String()`. */
export type TextContent = string | number | bigint

export interface DocumentProps<TNode> extends DocumentAttributes {
    /** `Page` elements. */
    readonly children?: TNode
}

export interface PageProps<TNode> extends PageAttributes {
    /** `View` and `Text` elements. */
    readonly children?: TNode
}

export interface ViewProps<TNode> extends ViewAttributes {
    /** `View` and `Text` elements. */
    readonly children?: TNode
}

export interface TextProps<TNode> extends TextAttributes {
    /**
     * Strings and numbers, concatenated; components inside `Text` may return
     * them too. Nested elements such as `View` or a nested `Text` are not part
     * of IR v0 yet and fail with `INVALID_DOCUMENT`.
     */
    readonly children?: TNode
}
