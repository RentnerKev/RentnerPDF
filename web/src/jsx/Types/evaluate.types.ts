import type { PageVariantName } from '../../components/Types/props.types.ts'
import type { SourceLocator } from '../../engine/Types/errors.types.ts'
import type { NoteNode, TextPart } from '../../ir/ir.generated.ts'
import type {
    CellNodeInput,
    DocumentInput,
    NodeInput,
    PageInput,
    RowNodeInput,
} from '../../ir/Types/input.types.ts'
import type { PdfElement } from './element.types.ts'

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
    | RegionItem
    | {
          readonly kind: 'note'
          readonly value: NoteNode
          readonly element: PdfElement
      }
    | {
          readonly kind: 'text-part'
          readonly value: Exclude<TextPart, string>
          readonly element: PdfElement
      }
    | { readonly kind: 'text'; readonly value: string }

/** A `Header` or `Footer`, which its `Page` takes like the prop. */
export interface RegionItem {
    readonly kind: 'region'
    readonly value: {
        readonly region: 'header' | 'footer'
        readonly on: PageVariantName | undefined
        /** Without children it has no node: the pages have no header. */
        readonly node: NodeInput | undefined
    }
    readonly element: PdfElement
}

/** The evaluated headers and footers of a `Page`, before it is built. */
export interface RegionItems {
    readonly header?: Item[]
    readonly footer?: Item[]
    /** Per variant: evaluated items, or `null` for a removed header or footer. */
    readonly variants: Partial<
        Record<
            PageVariantName,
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
