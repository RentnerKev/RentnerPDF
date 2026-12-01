// Component props shared by the own JSX runtime and, from Phase 3, the React
// components (`@rentnerkev/pdf/react`). `TNode` is the runtime's node type
// (`PdfNode` or `ReactNode`); all other props are identical, so switching
// between the paths is an import change. The `…Attributes` types are the
// props without children; the factories take them.
import type { Orientation, PageSize, Style } from '../../ir/ir.generated.ts'
import type { ImageSource, SvgSource } from '../../ir/Types/input.ts'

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

export interface SvgAttributes extends BoxAttributes {
    /**
     * SVG markup as a string, or the bytes of an `.svg` file. RentnerPDF
     * never loads files or URLs it references: raster images inside must be
     * `data:` URLs, and text uses the engine's fonts.
     */
    readonly src: SvgSource
    /** Replacement text for assistive technology. */
    readonly alt?: string
    /** Structure role for tagged PDF, for example `artifact` for a decorative graphic (used from Phase 5). */
    readonly role?: string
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
    /** Content elements: `View`, `Text`, `Image`, `Svg`, `PageBreak`, `Keep`. */
    readonly children?: TNode
}

export interface ViewProps<TNode> extends ViewAttributes {
    /** Content elements: `View`, `Text`, `Image`, `Svg`, `PageBreak`, `Keep`. */
    readonly children?: TNode
}

/** An image has no children. */
export type ImageProps = ImageAttributes

/** An SVG has no children; its content is `src`. */
export type SvgProps = SvgAttributes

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
