import type { SourceLocation } from '../../jsx/Types/element.types.ts'

/**
 * Stable warning codes, shared with the Rust engine (`rentnerpdf::WarningCode`)
 * except for `UNKNOWN_PROPERTY` and `UNKNOWN_OPTION`.
 * With `strict: true`, `UNKNOWN_CLASS`, `INVALID_VALUE` and `UNSUPPORTED_CLASS`
 * become `UNSUPPORTED_CLASS` errors, and the tagged-PDF warnings
 * `UNKNOWN_ROLE` and `MISSING_ALT_TEXT` become `INVALID_DOCUMENT` errors;
 * `IGNORED_VARIANT` and `NO_EFFECT` stay warnings. `NO_EFFECT` is a class
 * or a prop that changes nothing, for example `sum` in a table without
 * `totals` and `runningTotals`. `INVALID_THEME`
 * (`Engine.themeWarnings`) marks a part of the app theme the engine could
 * not read; it never becomes an error. `MISSING_GLYPH` lists characters of
 * a text node no registered font covers (they draw as empty boxes); `strict`
 * makes it a `FONT_NOT_FOUND` error. `UNREGISTERED_FONT` is text whose
 * `font-family` names no registered family, once per family; it uses the
 * default family and stays a warning. `UNSUPPORTED_SVG_FEATURE` reports a
 * skipped SVG feature and becomes an `UNSUPPORTED_IMAGE` error in strict mode.
 * `UNKNOWN_PROPERTY` is a property that a component does not know, such as
 * `language` instead of `lang`; it always stays a warning, and so do
 * `UNKNOWN_OPTION`, an option that a render or an engine does not know, and
 * `DEBUG_LAYOUT`: the pages show the boxes of the layout (`debugLayout`).
 * Strict-mode errors name the warning's code in `RentnerPdfError.warning`.
 */
export type RentnerPdfWarningCode =
    | 'UNKNOWN_CLASS'
    | 'INVALID_VALUE'
    | 'UNSUPPORTED_CLASS'
    | 'IGNORED_VARIANT'
    | 'NO_EFFECT'
    | 'INVALID_THEME'
    | 'UNKNOWN_ROLE'
    | 'MISSING_ALT_TEXT'
    | 'MISSING_GLYPH'
    | 'UNREGISTERED_FONT'
    | 'UNSUPPORTED_SVG_FEATURE'
    | 'UNKNOWN_PROPERTY'
    | 'UNKNOWN_OPTION'
    | 'DEBUG_LAYOUT'

/** A problem the engine worked around, for example an unknown class. */
export interface RenderWarning {
    readonly code: RentnerPdfWarningCode
    readonly message: string
    /**
     * IR path of the node, for example `pages[0].children[2]`, or
     * `pages[0].style.paddingTop` for a typed style property. Theme
     * warnings name the stylesheet's source (or `theme.stylesheets[<index>]`),
     * `theme.variables` or `rootFontSize`.
     */
    readonly path?: string
    /** The class the warning is about, for example `pading-4`. */
    readonly className?: string
    /** A replacement, for example the class `p-4` or the property `lang`. */
    readonly suggestion?: string
    /** JSX source of the node (development JSX runtime only). */
    readonly source?: SourceLocation
}

/**
 * Why content moved to another page or was forced onto one, shared with the
 * Rust engine (`rentnerpdf::WrapReason`):
 *
 * - `KEEP_WITH_NEXT`: moved to stay with the content after it
 *   (`keep-with-next`, `break-after-avoid`, `break-before-avoid`).
 * - `KEEP_TOGETHER`: a `break-inside-avoid` box moved to stay on one page.
 * - `KEEP_TOGETHER_TOO_TALL`: a `break-inside-avoid` box taller than a page
 *   was split anyway.
 * - `WIDOWS_ORPHANS`: lines moved for `widows` and `orphans`.
 * - `DOES_NOT_FIT`: moved because it did not fit in the rest of the page,
 *   for example a table row where a table breaks.
 * - `FORCED_OVERSIZE`: taller than a page, placed anyway; it overflows.
 */
export type WrapReason =
    | 'KEEP_WITH_NEXT'
    | 'KEEP_TOGETHER'
    | 'KEEP_TOGETHER_TOO_TALL'
    | 'WIDOWS_ORPHANS'
    | 'DOES_NOT_FIT'
    | 'FORCED_OVERSIZE'

/** A move or forced placement during pagination: "why did this block move?". */
export interface WrapDiagnostic {
    /**
     * Index of the output page, from 0 (not the printed page number): the
     * page the content could not stay on, or the page it overflows.
     */
    readonly pageIndex: number
    /** IR path of the node, for example `pages[0].children[3]`. */
    readonly path: string
    readonly reason: WrapReason
    /** A sentence explaining the reason. */
    readonly message: string
    /** JSX source of the node (development JSX runtime only). */
    readonly source?: SourceLocation
}

/** How the raster image's samples reached the PDF. */
export type ImageEmbedding =
    | 'jpeg-pass-through'
    | 'png-pass-through'
    | 'decoded'

/** One placement of a raster image, including raster images inside SVGs. */
export interface ImageDiagnostic {
    /** Zero-based index of the output page. */
    readonly pageIndex: number
    /** IR path of the image or its enclosing SVG. */
    readonly path: string
    readonly widthPx: number
    readonly heightPx: number
    /** Horizontal and vertical resolution along the image axes before clipping. */
    readonly effectiveDpiX: number
    readonly effectiveDpiY: number
    /** Encoded image and soft-mask bytes. Repeated placements can share these streams. */
    readonly embeddedBytes: number
    readonly embedding: ImageEmbedding
    /** JSX source of the node (development JSX runtime only). */
    readonly source?: SourceLocation
}

/**
 * PDF bytes as the engine returns them: a fresh buffer backed by an
 * `ArrayBuffer`, so `new Response(pdf)` and `new Blob([pdf])` accept it.
 */
export type PdfBytes = Uint8Array<ArrayBuffer>

export interface RenderResult {
    readonly pdf: PdfBytes
    readonly pageCount: number
    /**
     * Warnings in document order. A problem that repeats (the same class on
     * many nodes) is reported once, at its first node.
     */
    readonly warnings: readonly RenderWarning[]
    /** Wrap diagnostics in the order pagination met them. */
    readonly diagnostics: readonly WrapDiagnostic[]
    /** Raster placements in output page and drawing order. */
    readonly imageDiagnostics: readonly ImageDiagnostic[]
}
