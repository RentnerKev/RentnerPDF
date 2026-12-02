// Component props shared by the own JSX runtime and, from Phase 3, the React
// components (`@rentnerkev/pdf/react`). `TNode` is the runtime's node type
// (`PdfNode` or `ReactNode`); all other props are identical, so switching
// between the paths is an import change. The `…Attributes` types are the
// props without children; the factories take them.
import type {
    Dir,
    FacturX,
    HeaderScope,
    TableColumn as IrTableColumn,
    MarkerSelect,
    NumberFormat,
    Orientation,
    PageNumberFormat,
    PageNumbering,
    PageScope,
    PageSize,
    Relationship,
    RunningTotals,
    Standard,
    Style,
    StyleLength,
    TableTotals,
    TextAlign,
} from '../../ir/ir.generated.ts'
import type {
    AttachmentSource,
    ImageSource,
    LetterheadInput,
    SvgSource,
} from '../../ir/Types/input.ts'

/**
 * An outline entry (bookmark): a title, `{ title, level }`, or `false` to
 * keep a heading (`role="h1"` … `"h6"`) out of the outline. Headings are
 * entries automatically, titled with their text, at their heading level.
 */
export type BookmarkInput =
    | string
    | false
    | {
          /** Defaults to the text of a `Text`; other nodes need one. */
          readonly title?: string
          /** Nesting level from 1; defaults to the heading level, else 1. */
          readonly level?: number
      }

/** Anchor and outline props of every content node. */
export interface NavigationAttributes {
    /**
     * Anchor name: `Link href="#id"` jumps here, and so do links to
     * `file.pdf#id` from other documents. Unique in the document.
     */
    readonly id?: string
    /** Adds, changes or (with `false`) removes the node's outline entry. */
    readonly bookmark?: BookmarkInput
}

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
    /**
     * Base direction of every page, like `dir` on HTML's root element:
     * `'rtl'` for Arabic or Hebrew documents. Nodes inherit it unless they
     * set their own `dir`.
     */
    readonly dir?: Dir
    /** The application that created the content, for example `Billing 4.2`. */
    readonly creator?: string
    /**
     * Creation date written to the PDF: a `Date` (stored in UTC) or an ISO
     * 8601 string such as `2026-12-01` or `2026-12-01T09:30:00+01:00`.
     * Without it the PDF has no date, so the same input always gives the
     * same bytes. PDF/A requires it.
     */
    readonly creationDate?: Date | string
    /**
     * Standards the PDF conforms to: `'pdf-a-2b'`, `'pdf-a-2u'`,
     * `'pdf-a-3b'`, `'pdf-a-3u'` or `'pdf-ua-1'` (accessible PDF), or a list
     * with at most one of each family. The engine validates the document
     * while writing it; what the standard forbids fails the render with
     * `STANDARD_VIOLATION`. PDF/UA-1 implies `tagged` and needs `title`,
     * `lang` and alt text for every image and figure that is not
     * decorative.
     */
    readonly standard?: Standard | readonly Standard[]
    /**
     * Writes a tagged PDF: a structure tree in reading order with
     * headings, paragraphs, lists, tables and their header cells, figures
     * with alt text and links, and headers, footers, page numbers and
     * decoration marked as artifacts, so screen readers and reflow work.
     * Default `false`; `standard: 'pdf-ua-1'` implies it.
     */
    readonly tagged?: boolean
    /**
     * Files embedded in the PDF, such as the XML of an electronic invoice:
     * `{ name: 'factur-x.xml', src: xml, mimeType: 'text/xml',
     * description: 'Factur-X invoice', relationship: 'Alternative' }`.
     */
    readonly attachments?: readonly AttachmentAttributes[]
    /**
     * The Factur-X / ZUGFeRD descriptor in the XMP metadata, for an
     * invoice XML attached as `factur-x.xml` (needs a PDF/A-3 standard):
     * `{ conformanceLevel: 'EN 16931' }`.
     */
    readonly facturX?: FacturX
}

/** A file embedded in the PDF. */
export interface AttachmentAttributes {
    /** The file name viewers show, for example `factur-x.xml`; unique. */
    readonly name: string
    /** The content: bytes, or a string (embedded as UTF-8). */
    readonly src: AttachmentSource
    /** MIME type, for example `text/xml`. Required by PDF/A-3. */
    readonly mimeType?: string
    /** A description viewers show. Required by PDF/A-3. */
    readonly description?: string
    /**
     * How the file relates to the document; default `'Unspecified'`.
     * Written in PDF/A-3 (`/AFRelationship`).
     */
    readonly relationship?: Relationship
    /**
     * The file's modification date, like `creationDate`. Without it the
     * file has no date; in PDF/A-3 it gets the document's `creationDate`.
     */
    readonly modificationDate?: Date | string
}

/** Heading roles; the text of a heading is its outline entry too. */
export type HeadingRole = 'h1' | 'h2' | 'h3' | 'h4' | 'h5' | 'h6'

/**
 * Structure roles of a `Text` in tagged PDF: a paragraph (`p`, the
 * default), a heading, `caption`, `blockquote`, `code`, `label` (the
 * bullet or number of a list item), `presentation` (part of the enclosing
 * element) or `artifact` (decoration, left out of the structure).
 */
export type TextRole =
    | 'p'
    | HeadingRole
    | 'caption'
    | 'blockquote'
    | 'code'
    | 'label'
    | 'presentation'
    | 'none'
    | 'artifact'

/**
 * Structure roles of a `View`: grouping (`section`, `article`, `part`,
 * `div`, `blockquote`), a `figure` described by `alt`, a `list` of
 * `listitem`s, a `caption`, or a text role for a view whose texts form one
 * paragraph or heading. Without a role a view has no element of its own.
 */
export type ViewRole =
    | 'section'
    | 'article'
    | 'part'
    | 'div'
    | 'blockquote'
    | 'caption'
    | 'figure'
    | 'list'
    | 'listitem'
    | 'label'
    | 'p'
    | HeadingRole
    | 'code'
    | 'presentation'
    | 'none'
    | 'artifact'

/**
 * Structure roles of an `Image` or `Svg`: a `figure` (the default, needs
 * `alt`) or `artifact` for decoration; `alt=""` marks it decorative too.
 */
export type ImageRole = 'figure' | 'artifact' | 'presentation' | 'none'

/**
 * Structure roles of a `Table`: a data `table` (the default) or
 * `presentation` for a table that only arranges content.
 */
export type TableRole = 'table' | 'presentation' | 'none' | 'artifact'

/** Structure roles of a `Cell`: a header (`th`) or data (`td`) cell. */
export type CellRole = 'th' | 'td'

export interface PageAttributes extends BoxAttributes {
    /** `A3`, `A4`, `A5`, `Letter`, `Legal` or `{ width, height }` in points. */
    readonly size?: PageSize
    readonly orientation?: Orientation
    /**
     * Stationery: `{ src: pdfBytes, page: 0 }` draws that page of an existing
     * PDF behind the content of every page this template creates, at its own
     * size from the top left corner (above `bg-*`, below the content).
     */
    readonly letterhead?: LetterheadInput
    /**
     * Restarts the page numbers at `start` from this template on, or writes
     * them in another `format` (`'lower-roman'` for a preface). The PDF's
     * page labels show the same numbers.
     */
    readonly numbering?: PageNumbering
}

/**
 * Overrides for some pages of a template: its first page, odd or even pages
 * of the document, or its last page (where its content ends). `null`
 * removes the template's header, footer or letterhead on those pages.
 */
export interface PageVariantProps<TNode> {
    readonly header?: TNode | null
    readonly footer?: TNode | null
    readonly letterhead?: LetterheadInput | null
}

/**
 * Headers, footers and their variants. A header sits at the top and a
 * footer at the bottom of every page's content box (inside the page
 * padding); the content takes the space between them. A page takes each of
 * header, footer and letterhead from `last`, `first`, `odd`/`even`, then
 * the template itself, whichever sets it first.
 */
export interface PageRegionProps<TNode> {
    /** Content at the top of every page, for example a running title. */
    readonly header?: TNode
    /** Content at the bottom of every page, for example "Page 1 of 3". */
    readonly footer?: TNode
    readonly first?: PageVariantProps<TNode>
    readonly odd?: PageVariantProps<TNode>
    readonly even?: PageVariantProps<TNode>
    readonly last?: PageVariantProps<TNode>
}

/** A running marker and its value, for example the current customer. */
export interface MarkerAssignment {
    readonly name: string
    readonly value: string
}

/**
 * A running marker a text sets; without a value it takes the text, for
 * example a chapter heading.
 */
export interface TextMarkerAssignment {
    readonly name: string
    readonly value?: string
}

export interface ViewAttributes extends BoxAttributes, NavigationAttributes {
    /** Structure role for tagged PDF, for example `section` or `figure`. */
    readonly role?: ViewRole
    /** Replacement text for assistive technology: describes a `figure`. */
    readonly alt?: string
    /** Language of this subtree as a BCP 47 tag. */
    readonly lang?: string
    /**
     * Base direction of this subtree, as HTML's `dir`: text direction and
     * `text-start`/`text-end`, flex rows, grid and table columns, logical
     * sides (`ps-*`, `ms-*`) and the `rtl:`/`ltr:` variants. `'auto'` takes
     * the direction of the first strong character of the text inside.
     */
    readonly dir?: Dir
    /**
     * Sets running markers where the box starts, like CSS `string-set`:
     * `<Marker name="customer" />` in a header or footer shows the value
     * on every page.
     */
    readonly marker?: MarkerAssignment | readonly MarkerAssignment[]
}

export interface LinkAttributes extends ViewAttributes {
    /**
     * `#id` jumps to the node with that `id`; an `http`, `https`, `mailto`
     * or `tel` URI opens in the viewer's application.
     */
    readonly href: string
}

export interface AnchorAttributes {
    /** The anchor name that `Link href="#id"` jumps to. */
    readonly id: string
    /** An outline entry at the anchor's position. */
    readonly bookmark?: BookmarkInput
}

export interface TextAttributes extends BoxAttributes, NavigationAttributes {
    /** Structure role for tagged PDF, for example `h1`; default `p`. */
    readonly role?: TextRole
    /** Language of this text as a BCP 47 tag. */
    readonly lang?: string
    /**
     * Base direction of this text; `'auto'` detects it for every line of
     * input (as without any `dir`).
     */
    readonly dir?: Dir
    /** Replacement text for assistive technology. */
    readonly alt?: string
    /**
     * Sets running markers where the text starts: a name takes the text as
     * value (`<Text role="h1" marker="chapter">Results</Text>`).
     */
    readonly marker?:
        | string
        | TextMarkerAssignment
        | readonly (string | TextMarkerAssignment)[]
}

/** Content of a `text()` node; numbers are converted with `String()`. */
export type TextValue = string | number | bigint

/** The current page's number. */
export interface PageNumberProps {
    /** How the number is written; default the template's `numbering.format`, else decimal. */
    readonly format?: PageNumberFormat
}

/** The number of pages of the document, or of the page template (`'section'`). */
export interface TotalPagesProps {
    /** Default `'document'`. */
    readonly scope?: PageScope
    /** How the count is written; default decimal. */
    readonly format?: PageNumberFormat
}

/**
 * A running marker's value on the current page, like CSS `string()`:
 * `first` (default) and `last` take the first or last value set on the
 * page, else the value in effect where the page starts; `start` the value
 * in effect at the top of the page; `first-except` is empty on pages that
 * set the marker.
 */
export interface MarkerProps {
    readonly name: string
    readonly select?: MarkerSelect
}

export interface ImageAttributes extends BoxAttributes, NavigationAttributes {
    /**
     * The image file as bytes: PNG, JPEG, GIF (first frame) or WebP. Read
     * files or fetch URLs yourself; RentnerPDF never touches paths or the
     * network.
     */
    readonly src: ImageSource
    /**
     * Replacement text for assistive technology; `""` marks a decorative
     * image. Tagged documents warn about images without it (`strict` and
     * PDF/UA-1: an error).
     */
    readonly alt?: string
    /** Structure role for tagged PDF: `figure` (default) or `artifact` for decoration. */
    readonly role?: ImageRole
}

export interface SvgAttributes extends BoxAttributes, NavigationAttributes {
    /**
     * SVG markup as a string, or the bytes of an `.svg` file. RentnerPDF
     * never loads files or URLs it references: raster images inside must be
     * `data:` URLs, and text uses the engine's fonts.
     */
    readonly src: SvgSource
    /**
     * Replacement text for assistive technology; `""` marks a decorative
     * graphic. Tagged documents warn about SVGs without it (`strict` and
     * PDF/UA-1: an error).
     */
    readonly alt?: string
    /** Structure role for tagged PDF: `figure` (default) or `artifact` for decoration. */
    readonly role?: ImageRole
}

/**
 * How a column of an element table is laid out: `width` (points,
 * `'auto'`, `'1fr'`, `'30mm'`, `'25%'`), the default text `align` of its
 * cells, and for number columns `sum` (running totals) and `format` (how
 * `value` cells and sums are written).
 */
export type TableColumnLayout = Pick<
    IrTableColumn,
    'width' | 'align' | 'sum' | 'format'
>

/**
 * Props of both element and data-driven tables. Tables set no markers; a
 * `View` around the table can.
 */
export interface TableBaseAttributes extends Omit<
    ViewAttributes,
    'marker' | 'role' | 'alt'
> {
    /** Structure role for tagged PDF: `table` (default) or `presentation` for layout. */
    readonly role?: TableRole
    /** Classes every cell gets before its own, for example `px-2 py-1`. */
    readonly cellClassName?: string
    /** Repeat the header rows on every page the table spans (default `true`). */
    readonly repeatHeader?: boolean
    /**
     * Repeat the footer rows on every page the table spans (default `true`;
     * data tables: the `totals` row, default `false`, as it shows the
     * grand totals).
     */
    readonly repeatFooter?: boolean
    /**
     * Carried-forward and brought-forward rows with the running sums of the
     * `sum` columns at every page break of the table.
     */
    readonly runningTotals?: RunningTotals
}

export interface TableAttributes extends TableBaseAttributes {
    /** One layout description per column. */
    readonly columns?: readonly TableColumnLayout[]
    /** Element tables have `Row` children instead of `data`. */
    readonly data?: undefined
}

/**
 * A cell value of a data-driven table: a string, a number or bigint
 * (written with `String()`, or integer minor units in a number column), or
 * `null`/`undefined` for an empty cell.
 */
export type TableCellValue = string | number | bigint | null | undefined

/** The keys of `Row` whose values a table cell can show. */
export type TableColumnKey<Row extends object> = {
    [Key in keyof Row & string]: [Row[Key]] extends [TableCellValue]
        ? Key
        : never
}[keyof Row & string]

/** What every column of a data-driven table has. */
export interface TableColumnBase<Key extends string> {
    /** The row property the column shows. */
    readonly key: Key
    /** The text of the column's header cell. */
    readonly header?: string
    /** Points, `'auto'` (default), `'1fr'`, a length such as `'30mm'`, or `'25%'`. */
    readonly width?: StyleLength
    /** Default text alignment of the column's cells, header included. */
    readonly align?: TextAlign
    /** Classes of the column's body cells, after the table's `cellClassName`. */
    readonly className?: string
}

/** A text column: strings, and numbers written with `String()`. */
export interface TextTableColumn<
    Key extends string,
> extends TableColumnBase<Key> {
    readonly sum?: false
    readonly format?: undefined
}

/**
 * A number column of integers in minor units (cents): written with
 * `format`, added up with `sum` in running totals and the totals row.
 */
export interface NumberTableColumn<
    Key extends string,
> extends TableColumnBase<Key> {
    /** Add the column's values in the running totals and the totals row. */
    readonly sum?: boolean
    /** How the values and sums are written, for example `1.234,56 €`. */
    readonly format?: NumberFormat
}

/**
 * A column of `<Table data columns>`: which property of the rows it shows,
 * its header, width, alignment and classes. Columns with `format` or
 * `sum` hold numbers in integer minor units; the others show text.
 *
 * ```ts
 * const columns = [
 *     { key: 'name', header: 'Item', width: '1fr' },
 *     { key: 'amountCents', header: 'Amount', align: 'right', sum: true,
 *       format: { minorUnits: 2, decimal: ',', group: '.', suffix: ' €' } },
 * ] satisfies TableColumn<Item>[]
 * ```
 */
export type TableColumn<Row extends object = Record<string, TableCellValue>> = {
    [Key in TableColumnKey<Row>]: [Row[Key]] extends [number | null | undefined]
        ? NumberTableColumn<Key>
        : TextTableColumn<Key>
}[TableColumnKey<Row>]

/**
 * A data-driven table (D-09): one row per item of `data`, one cell per
 * column. The rows travel to the engine as columns of compact data and are
 * laid out like `Row`/`Cell` tables, with repeated header rows, zebra rows
 * (`rowClassName="odd:bg-gray-50"`), running totals and a totals row.
 */
export interface DataTableAttributes<
    Row extends object,
> extends TableBaseAttributes {
    /** The rows: objects whose `key` properties the columns show. */
    readonly data: readonly Row[]
    /** The columns, typed with `satisfies TableColumn<Row>[]`. */
    readonly columns: readonly TableColumn<Row>[]
    /** Classes of every body row; `odd:`/`even:` count the body rows. */
    readonly rowClassName?: string
    /** Classes of the header row built from the columns' `header`s. */
    readonly headerClassName?: string
    /**
     * A totals row after the body rows: `label` over the columns before the
     * first `sum` column, then the total of every `sum` column.
     */
    readonly totals?: TableTotals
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
    /**
     * Structure role for tagged PDF: `th` for a header cell, `td` for a
     * data cell. Cells of header rows default to `th`, others to `td`.
     */
    readonly role?: CellRole
    /**
     * The cells a header cell applies to: `col` (the default in header
     * rows), `row` (the default elsewhere, for `role="th"` in body rows)
     * or `both`.
     */
    readonly scope?: HeaderScope
    /** Language of this cell as a BCP 47 tag. */
    readonly lang?: string
    /** Base direction of this cell's content. */
    readonly dir?: Dir
}

export interface KeepAttributes extends ViewAttributes {
    /** Also keep the group on the same page as the box that follows it (`keep-with-next`). */
    readonly withNext?: boolean
}

export interface DocumentProps<TNode> extends DocumentAttributes {
    /** `Page` elements. */
    readonly children?: TNode
}

export interface PageProps<TNode>
    extends PageAttributes, PageRegionProps<TNode> {
    /** Content elements: `View`, `Text`, `Image`, `Svg`, `Table`, `Link`, `Anchor`, `PageBreak`, `Keep`. */
    readonly children?: TNode
}

export interface ViewProps<TNode> extends ViewAttributes {
    /** Content elements: `View`, `Text`, `Image`, `Svg`, `Table`, `Link`, `Anchor`, `PageBreak`, `Keep`. */
    readonly children?: TNode
}

export interface TableProps<TNode> extends TableAttributes {
    /** `Row` elements; header rows come first and footer rows last. */
    readonly children?: TNode
}

export interface DataTableProps<
    Row extends object,
> extends DataTableAttributes<Row> {
    /** A data table's rows come from `data`. */
    readonly children?: undefined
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

/** An SVG has no children; its content is `src`. */
export type SvgProps = SvgAttributes

/** A page break takes no props. */
export type PageBreakProps = Record<never, never>

export interface LinkProps<TNode> extends LinkAttributes {
    /** The clickable content: `View`, `Text`, `Image`, `Svg` and so on. */
    readonly children?: TNode
}

/** An anchor has no children. */
export type AnchorProps = AnchorAttributes

export interface KeepProps<TNode> extends KeepAttributes {
    /** The content to keep together on one page. */
    readonly children?: TNode
}

export interface TextProps<TNode> extends TextAttributes {
    /**
     * Strings and numbers, concatenated, and the placeholders `PageNumber`,
     * `TotalPages` and `Marker`; components inside `Text` may return them
     * too. Nested elements such as `View` or a nested `Text` are not part of
     * IR v0 yet and fail with `INVALID_DOCUMENT`.
     */
    readonly children?: TNode
}
