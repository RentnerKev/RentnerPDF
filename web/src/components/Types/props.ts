// Component props shared by the own JSX runtime and, from Phase 3, the React
// components (`@rentnerkev/pdf/react`). `TNode` is the runtime's node type
// (`PdfNode` or `ReactNode`); all other props are identical, so switching
// between the paths is an import change. The `…Attributes` types are the
// props without children; the factories take them.
import type {
    Orientation,
    PageSize,
    RunningTotals,
    Style,
    TableColumn,
} from '../../ir/ir.generated.ts'
import type { ImageSource } from '../../ir/Types/input.ts'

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

export interface ImageAttributes extends BoxAttributes {
    /**
     * The image file as bytes: PNG, JPEG, GIF (first frame) or WebP. Read
     * files or fetch URLs yourself; RentnerPDF never touches paths or the
     * network.
     */
    readonly src: ImageSource
    /** Replacement text for assistive technology. */
    readonly alt?: string
    /** Structure role for tagged PDF, for example `artifact` for a decorative image (used from Phase 5). */
    readonly role?: string
}

export interface TableAttributes extends ViewAttributes {
    /**
     * One description per column: `width` (points, `'auto'`, `'1fr'`,
     * `'30mm'`, `'25%'`), the default text `align` of its cells, and for
     * number columns `sum` (running totals) and `format` (how `value`
     * cells and sums are written).
     */
    readonly columns?: readonly TableColumn[]
    /** Classes every cell gets before its own, for example `px-2 py-1`. */
    readonly cellClassName?: string
    /** Repeat the header rows on every page the table spans (default `true`). */
    readonly repeatHeader?: boolean
    /** Repeat the footer rows on every page the table spans (default `true`). */
    readonly repeatFooter?: boolean
    /**
     * Carried-forward and brought-forward rows with the running sums of the
     * `sum` columns at every page break of the table.
     */
    readonly runningTotals?: RunningTotals
}

export interface RowAttributes extends BoxAttributes {
    /** A header row: first in the table and repeated on every page. */
    readonly header?: boolean
    /** A footer row: last in the table and repeated on every page. */
    readonly footer?: boolean
}

export interface CellAttributes extends BoxAttributes {
    /** Columns the cell spans (1 to 1,000). */
    readonly colSpan?: number
    /** Rows the cell spans within its header, body or footer rows. */
    readonly rowSpan?: number
    /**
     * A number in integer minor units (cents), at most
     * `Number.MAX_SAFE_INTEGER` in magnitude. A cell without children shows
     * it with its column's `format`; `sum` columns add it up.
     */
    readonly value?: number
    /** Structure role for tagged PDF, for example `th` (used from Phase 5). */
    readonly role?: string
    /** Language of this cell as a BCP 47 tag. */
    readonly lang?: string
}

export interface KeepAttributes extends ViewAttributes {
    /** Also keep the group on the same page as the box that follows it (`keep-with-next`). */
    readonly withNext?: boolean
}

export interface DocumentProps<TNode> extends DocumentAttributes {
    /** `Page` elements. */
    readonly children?: TNode
}

export interface PageProps<TNode> extends PageAttributes {
    /** Content elements: `View`, `Text`, `Image`, `Table`, `PageBreak`, `Keep`. */
    readonly children?: TNode
}

export interface ViewProps<TNode> extends ViewAttributes {
    /** Content elements: `View`, `Text`, `Image`, `Table`, `PageBreak`, `Keep`. */
    readonly children?: TNode
}

export interface TableProps<TNode> extends TableAttributes {
    /** `Row` elements; header rows come first and footer rows last. */
    readonly children?: TNode
}

export interface RowProps<TNode> extends RowAttributes {
    /** `Cell` elements. */
    readonly children?: TNode
}

export interface CellProps<TNode> extends CellAttributes {
    /**
     * Content elements, or strings and numbers, which become one text node
     * styled by the cell's classes.
     */
    readonly children?: TNode
}

/** An image has no children. */
export type ImageProps = ImageAttributes

/** A page break takes no props. */
export type PageBreakProps = Record<never, never>

export interface KeepProps<TNode> extends KeepAttributes {
    /** The content to keep together on one page. */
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
