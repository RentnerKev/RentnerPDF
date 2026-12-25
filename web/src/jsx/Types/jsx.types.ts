import type { Component, Key, PdfElement } from './element.types.ts'

// TypeScript reads the JSX types from the runtime module that
// `jsxImportSource` selects; both runtimes re-export this namespace.
export declare namespace JSX {
    /** What a JSX expression evaluates to: a lazy element. */
    type Element = PdfElement
    /** Components may return any node, including a promise (async components). */
    type ElementType = Component<never>
    interface ElementChildrenAttribute {
        children: unknown
    }
    interface IntrinsicAttributes {
        key?: Key | null | undefined
    }
    /** RentnerPDF has no intrinsic (lowercase) elements. */
    type IntrinsicElements = Record<never, never>
}
