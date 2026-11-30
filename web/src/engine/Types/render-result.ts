import type { SourceLocation } from '../../jsx/Types/element.ts'

/**
 * Stable warning codes shared with the Rust engine (`rentnerpdf::WarningCode`).
 * With `strict: true`, `UNKNOWN_CLASS`, `INVALID_VALUE` and `UNSUPPORTED_CLASS`
 * become `UNSUPPORTED_CLASS` errors; `IGNORED_VARIANT` and `NO_EFFECT` stay
 * warnings.
 */
export type RentnerPdfWarningCode =
    | 'UNKNOWN_CLASS'
    | 'INVALID_VALUE'
    | 'UNSUPPORTED_CLASS'
    | 'IGNORED_VARIANT'
    | 'NO_EFFECT'

/** A problem the engine worked around, for example an unknown class. */
export interface RenderWarning {
    readonly code: RentnerPdfWarningCode
    readonly message: string
    /**
     * IR path of the node, for example `pages[0].children[2]`, or
     * `pages[0].style.paddingTop` for a typed style property.
     */
    readonly path?: string
    /** The class the warning is about, for example `pading-4`. */
    readonly class?: string
    /** A replacement class, for example `p-4`. */
    readonly suggestion?: string
    /** JSX source of the node (development JSX runtime only). */
    readonly source?: SourceLocation
}

export interface RenderResult {
    readonly pdf: Uint8Array
    readonly pageCount: number
    /**
     * Warnings in document order. A problem that repeats (the same class on
     * many nodes) is reported once, at its first node.
     */
    readonly warnings: readonly RenderWarning[]
}
