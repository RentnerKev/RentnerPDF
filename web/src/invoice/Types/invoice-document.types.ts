import type {
    DataTableProps,
    DocumentAttributes,
    DocumentProps,
    FooterProps,
    PageAttributes,
    PageNumberProps,
    PageProps,
    QrCodeProps,
    TextProps,
    TotalPagesProps,
    ViewProps,
} from '../../components/Types/props.types.ts'
import type { BackgroundSource } from '../../ir/Types/input.types.ts'
import type { Invoice, InvoiceProfile } from './invoice.types.ts'
import type { InvoiceLineRow, InvoiceTotalRow } from './presentation.types.ts'

/** Classes for the parts of an `InvoiceDocument`. @experimental */
export interface InvoiceDocumentClassNames {
    /** The heading with the type and number of the invoice. */
    readonly title?: string
    /** The table of the lines. */
    readonly lines?: string
    /** The header row of that table, which every page repeats. */
    readonly header?: string
    /** The table of the totals. */
    readonly totals?: string
}

/** The properties of `InvoiceDocument`, with those of a `Document`. @experimental */
export interface InvoiceDocumentProps<TNode> extends Omit<
    DocumentAttributes,
    'facturX' | 'formFields'
> {
    /** An invoice from `createInvoice()`. */
    readonly invoice: Invoice
    /** The profile of the XML: `'EN 16931'` by default, or `'XRECHNUNG'`. */
    readonly profile?: InvoiceProfile
    /**
     * The language of the page: German labels for `'de'` and tags such as
     * `'de-AT'`, English ones for all others. Defaults to German for a buyer
     * in Germany, Austria or Liechtenstein, and to English otherwise.
     */
    readonly lang?: string
    /**
     * Stationery for every page, such as `file('letterhead.pdf')`. The
     * content then leaves 45 mm at the top and 30 mm at the bottom. The
     * WebAssembly engine, and with it every browser, cannot draw it in an
     * e-invoice: use a `logo` there.
     */
    readonly letterhead?: PageAttributes['letterhead']
    /**
     * An image or SVG for the top right corner of the first page, at most
     * 60 mm wide and 20 mm high. A `letterhead` takes its place.
     */
    readonly logo?: BackgroundSource
    /** Text or elements between the title and the lines. */
    readonly intro?: TNode
    /** Text or elements at the end, after the payment terms and the notes. */
    readonly outro?: TNode
    /** Classes of the pages, such as `font-serif` or other margins. */
    readonly className?: string
    readonly classNames?: InvoiceDocumentClassNames
}

/** The components that an `InvoiceDocument` consists of, with their props. */
export interface InvoiceDocumentParts<TNode> {
    readonly Document: DocumentProps<TNode>
    readonly Page: PageProps<TNode>
    readonly Footer: FooterProps<TNode>
    readonly View: ViewProps<TNode>
    readonly Text: TextProps<TNode>
    readonly QrCode: QrCodeProps
    readonly Table:
        | DataTableProps<InvoiceLineRow, TNode>
        | DataTableProps<InvoiceTotalRow, TNode>
    readonly PageNumber: PageNumberProps
    readonly TotalPages: TotalPagesProps
}

/** Creates an element of one of the parts in one of the JSX runtimes. */
export type CreateInvoicePart<TNode> = <
    Name extends keyof InvoiceDocumentParts<TNode>,
>(
    name: Name,
    props: InvoiceDocumentParts<TNode>[Name],
    ...children: readonly (TNode | string | null)[]
) => TNode
