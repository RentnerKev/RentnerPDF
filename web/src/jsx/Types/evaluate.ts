import type { SourceLocator } from '../../engine/Types/errors.ts'
import type { Placeholder, TextPart } from '../../ir/ir.generated.ts'
import type {
    CellNodeInput,
    DocumentInput,
    NodeInput,
    PageInput,
    RowNodeInput,
} from '../../ir/Types/input.ts'
import type { PdfElement } from './element.ts'

/** A rendered child before its parent places it. */
export type Item =
    | {
          readonly kind: 'document'
          readonly value: DocumentInput
          readonly element: PdfElement
      }
    | {
          readonly kind: 'page'
          readonly value: PageInput
          readonly element: PdfElement
      }
    | {
          readonly kind: 'node'
          readonly value: NodeInput
          readonly element: PdfElement
      }
    | {
          readonly kind: 'row'
          readonly value: { t: 'row' } & RowNodeInput
          readonly element: PdfElement
      }
    | {
          readonly kind: 'cell'
          readonly value: { t: 'cell' } & CellNodeInput
          readonly element: PdfElement
      }
    | {
          readonly kind: 'field'
          readonly value: Placeholder
          readonly element: PdfElement
      }
    | {
          readonly kind: 'inline'
          readonly value: Extract<TextPart, { t: 'span' }>
          readonly element: PdfElement
      }
    | { readonly kind: 'text'; readonly value: string }

/** The evaluated header and footer props of a `Page`, before it is built. */
export interface RegionItems {
    readonly header?: Item[]
    readonly footer?: Item[]
    /** Per variant: evaluated items, or `null` for a removed header or footer. */
    readonly variants: Partial<
        Record<
            'first' | 'odd' | 'even' | 'last',
            {
                readonly header?: Item[] | null
                readonly footer?: Item[] | null
            }
        >
    >
}

/**
 * What the `cell` of a data table's columns returned, evaluated: by column
 * index, the items of every row.
 */
export type CustomCellItems = ReadonlyMap<number, readonly Item[][]>

/** State of one evaluation. */
export interface Evaluation {
    /** `renderSync`: async components and promise children are errors. */
    readonly sync: boolean
    /** Stops the evaluation: no component runs after it aborts. */
    readonly signal: AbortSignal | undefined
    /** IR objects built from elements whose JSX source is known. */
    elements: WeakMap<object, PdfElement> | undefined
}

/** An evaluated element tree. */
export interface Evaluated {
    readonly document: DocumentInput
    /** Finds the JSX source of an IR path; absent without source locations. */
    readonly locate?: SourceLocator
}
