import type { SourceLocator } from '../../engine/Types/errors.ts'
import type { Document, Node, Page } from '../../ir/ir.generated.ts'
import type { PdfElement } from './element.ts'

/** A rendered child before its parent places it. */
export type Item =
    | {
          readonly kind: 'document'
          readonly value: Document
          readonly element: PdfElement
      }
    | {
          readonly kind: 'page'
          readonly value: Page
          readonly element: PdfElement
      }
    | {
          readonly kind: 'node'
          readonly value: Node
          readonly element: PdfElement
      }
    | { readonly kind: 'text'; readonly value: string }

/** State of one evaluation. */
export interface Evaluation {
    /** `renderSync`: async components and promise children are errors. */
    readonly sync: boolean
    /** IR objects built from elements whose JSX source is known. */
    elements: WeakMap<object, PdfElement> | undefined
}

/** An evaluated element tree. */
export interface Evaluated {
    readonly document: Document
    /** Finds the JSX source of an IR path; absent without source locations. */
    readonly locate?: SourceLocator
}
