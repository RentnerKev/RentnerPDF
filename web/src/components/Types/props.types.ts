// Component props shared by the own JSX runtime and, from Phase 3, the React
// components (`@rentnerkev/pdf/react`). `TNode` is the runtime's node type
// (`PdfNode` or `ReactNode`); all other props are identical, so switching
// between the paths is an import change. The `…Attributes` types are the
// props without children; the factories take them.
import type { Invoice } from '../../invoice/Types/invoice.types.ts'
import type { EInvoiceOptions } from '../../invoice/Types/presentation.types.ts'
import type {
    Dir,
    FacturX,
    Field,
    FieldOption,
    FormField,
    HeaderScope,
    Hyphenation,
    InitialView,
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
    XmpSchema,
} from '../../ir/ir.generated.ts'
import type {
    AttachmentSource,
    CellNodeInput,
    BackgroundSource,
    ImageSource,
    LetterheadInput,
    LetterheadSource,
    SvgSource,
} from '../../ir/Types/input.types.ts'
import type { QrErrorCorrection } from '../../qr/Types/qr.types.ts'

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

/** Values for tools around the PDF, such as a live preview. */
export interface DatasetAttributes {
    /**
     * Values that `<PdfPreview onElementClick>` reports for this element. In
     * JSX, write them as attributes: `data-line-id="7"` is `{ lineId: '7' }`.
     * They are not part of the PDF.
     */
    readonly dataset?: Readonly<Record<string, string | number | boolean>>
}

/** Anchor and outline props of every content node. */
export interface NavigationAttributes extends DatasetAttributes {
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

/** The image behind a box. */
export interface BackgroundAttributes {
    /**
     * An image behind the content and above the `bg-*` color, as with
     * `background-image` in CSS: SVG markup, the bytes of an image or `.svg`
     * file, or a `data:` URL with them. Classes such as `bg-cover`,
     * `bg-center` and `bg-no-repeat` place it; without them, it is repeated
     * in its natural size. It is decoration: use an `Image` for content.
     */
    readonly background?: BackgroundSource
}

/** Document metadata. */
export interface DocumentAttributes {
    readonly title?: string
    readonly author?: string
    readonly subject?: string
    readonly keywords?: readonly string[]
    /** Natural language of the document as a BCP 47 tag, for example `de-DE`. */
    readonly lang?: string
    /** Limits and whole-word exceptions for automatic hyphenation in this document. */
    readonly hyphenation?: Hyphenation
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
     * same bytes. PDF/A requires it. With `eInvoice` it defaults to midnight
     * UTC of the invoice's `issueDate`.
     */
    readonly creationDate?: Date | string
    /**
     * Date of the last change, like `creationDate`, which it defaults to.
     */
    readonly modificationDate?: Date | string
    /**
     * Custom XMP metadata: properties of your own namespaces, for example
     * `[{ namespace: 'https://example.com/ns/archive/1.0/', prefix:
     * 'archive', properties: [{ name: 'recordId', value: 'R-2026-0042',
     * description: 'The record in the archive' }] }]`. Values are text,
     * numbers, booleans or lists of text. PDF/A-1 to PDF/A-3 need a
     * `description` of every property.
     */
    readonly xmp?: readonly XmpSchema[]
    /**
     * Standards the PDF conforms to: a PDF/A level (`'pdf-a-1a'`,
     * `'pdf-a-1b'`, `'pdf-a-2a'`, `'pdf-a-2b'`, `'pdf-a-2u'`, `'pdf-a-3a'`,
     * `'pdf-a-3b'`, `'pdf-a-3u'`, `'pdf-a-4'`, `'pdf-a-4f'`, `'pdf-a-4e'`)
     * or `'pdf-ua-1'` (accessible PDF), or a list with at most one of each
     * family. The engine validates the document while writing it; what the
     * standard forbids fails the render with `STANDARD_VIOLATION`.
     * PDF/UA-1 and the `a` levels imply `tagged` and need `lang` and alt
     * text for every image and figure that is not decorative; PDF/UA-1
     * also needs `title` and combines only with PDF/A-2 and PDF/A-3.
     */
    readonly standard?: Standard | readonly Standard[]
    /**
     * Writes a tagged PDF: a structure tree in reading order with
     * headings, paragraphs, lists, tables and their header cells, figures
     * with alt text and links, and headers, footers, page numbers and
     * decoration marked as artifacts, so screen readers and reflow work.
     * Defaults to true for documents with form fields and false otherwise.
     * `'pdf-ua-1'` and the PDF/A `a` levels imply it.
     */
    readonly tagged?: boolean
    /**
     * Draws the boxes of the layout over the pages, with their padding and
     * margin, to see why something is where it is. The layout stays the
     * same. The option `debugLayout` of a render or of `configurePdf()` does
     * the same without a change of the document, and it wins over this one.
     * The result has a `DEBUG_LAYOUT` warning, which `renderDetailed()`
     * returns and `onWarning` receives. A `standard` makes it an error.
     */
    readonly debugLayout?: boolean
    /**
     * How a reader opens the PDF: `{ page: 3, zoom: 'page-width', layout:
     * 'spread', sidebar: 'outline' }` opens page 3, fitted to the width of
     * the window, with two pages side by side and the bookmarks next to
     * them. `print: true` asks for the print dialog, which PDF/A forbids.
     * Every reader follows only a part of it, and the user can change it.
     */
    readonly initialView?: InitialView
    /**
     * Files embedded in the PDF, such as the XML of an electronic invoice:
     * `{ name: 'factur-x.xml', src: xml, mimeType: 'text/xml',
     * description: 'Factur-X invoice', relationship: 'Alternative' }`.
     */
    readonly attachments?: readonly AttachmentAttributes[]
    /**
     * Interactive fields on 1-based physical output pages, positioned in points
     * from the top left. Within each page, the PDF records fields after links
     * in array order. Arrange boxes in reading order for viewers such as
     * PDF.js that use their positions for keyboard navigation.
     * Fields enable tagging by default. PDF/A and PDF/UA profiles currently
     * reject interactive fields.
     */
    readonly formFields?: readonly FormField[]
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
    /** MIME type, for example `text/xml`. Required by PDF/A-3 and PDF/A-4. */
    readonly mimeType?: string
    /** A description viewers show. Required by PDF/A-3 and PDF/A-4. */
    readonly description?: string
    /**
     * How the file relates to the document; default `'Unspecified'`.
     * Written in PDF/A-3 and PDF/A-4 (`/AFRelationship`).
     */
    readonly relationship?: Relationship
    /**
     * The file's modification date, like `creationDate`. Without it the
     * file has no date; in PDF/A-3 and PDF/A-4 it gets the document's
     * `creationDate`.
     */
    readonly modificationDate?: Date | string
}

/** Heading roles; the text of a heading is its outline entry too. */
export type HeadingRole = 'h1' | 'h2' | 'h3' | 'h4' | 'h5' | 'h6'

type TextStructureRole =
    'span' | 'em' | 'strong' | 'note' | 'reference' | 'formula'

/**
 * Structure roles of a `Text` in tagged PDF include paragraphs, headings,
 * list items and labels, inline emphasis, notes, references and formulas.
 * A `listitem` directly in a `list` shows the marker that `list-disc` or
 * another class sets.
 */
export type TextRole =
    | 'p'
    | HeadingRole
    | TextStructureRole
    | 'caption'
    | 'blockquote'
    | 'code'
    | 'listitem'
    | 'label'
    | 'presentation'
    | 'none'
    | 'artifact'

/**
 * Structure roles of a `View`: grouping (`section`, `article`, `part`,
 * `div`, `blockquote`), a `figure` described by `alt`, a `list` of
 * `listitem`s, a `caption`, or a text role for a view whose texts form one
 * paragraph or heading. Without a role a view has no element of its own.
 * A `list` numbers its items for classes such as `list-decimal`.
 */
export type ViewRole =
    | 'section'
    | 'article'
    | 'part'
    | 'div'
    | 'blockquote'
    | 'caption'
    | 'figure'
    | 'toc'
    | 'tocitem'
    | 'toci'
    | TextStructureRole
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

export interface PageAttributes extends BoxAttributes, BackgroundAttributes {
    /**
     * A named size from `A0` to `A6`, `B4`, `B5`, `Letter`, `Legal` or
     * `Tabloid`, or `{ width: '100mm', height: '62mm' }` in `mm`, `cm`, `in`,
     * `pt` or `px`; numbers are points. Defaults to `A4`.
     */
    readonly size?: PageSize
    readonly orientation?: Orientation
    /**
     * Stationery: `file('letterhead.pdf')` or the bytes of a PDF draw its
     * first page behind the content of every page this template creates, and
     * `{ src: file('letterhead.pdf'), page: 1 }` its second one, at its own
     * size from the top left corner (above `bg-*`, below the content). In a
     * document with a `standard`, only the native engine draws it; the
     * WebAssembly engine fails with `UNSUPPORTED_LETTERHEAD`.
     */
    readonly letterhead?: LetterheadInput | LetterheadSource
    /**
     * Restarts the page numbers at `start` from this template on, or writes
     * them in another `format` (`'lower-roman'` for a preface). The PDF's
     * page labels show the same numbers.
     */
    readonly numbering?: PageNumbering
    /**
     * Mirrors the margins for double-sided printing: on even pages of the
     * document, the left and right padding swap places, so the inner
     * (binding) margin is on the right. Headers, footers and content keep
     * their width and move with it. Default `false`.
     */
    readonly mirrorMargins?: boolean
}

/**
 * Overrides for some pages of a template: its first page, odd or even pages
 * of the document, or its last page (where its content ends). `null`
 * removes the template's header, footer or letterhead on those pages.
 */
export interface PageVariantProps<TNode> {
    readonly header?: TNode | null
    readonly footer?: TNode | null
    readonly letterhead?: LetterheadInput | LetterheadSource | null
}

/**
 * Headers, footers and their variants as props; the components `Header`
 * and `Footer` inside the `Page` do the same. A header sits at the top and
 * a footer at the bottom of every page's content box (inside the page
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

export interface ViewAttributes
    extends BoxAttributes, NavigationAttributes, BackgroundAttributes {
    /** Structure role for tagged PDF, for example `section` or `figure`. */
    readonly role?: ViewRole
    /**
     * The number of the first item of a `list`, as in `<ol start="5">`:
     * a whole number, by default 1.
     */
    readonly start?: number
    /** Describes a `figure` or `formula`. An empty string marks a figure as decorative. */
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

/** The attributes of a list. */
export interface ListAttributes extends Omit<ViewAttributes, 'role' | 'alt'> {
    /**
     * Numbers the items, as HTML's `<ol>`. Without it they have bullets.
     * `className` can set other markers: `list-[lower-alpha]`, `list-none`.
     */
    readonly ordered?: boolean
}

/** The attributes of a list item. */
export type ListItemAttributes = Omit<ViewAttributes, 'role' | 'alt' | 'start'>

type LinkDestination =
    | {
          /**
           * `#id` jumps to the node with that `id`; an `http`, `https`,
           * `mailto` or `tel` URI opens in the viewer's application.
           * Takes precedence over `src` when both are supplied.
           */
          readonly href: string
          readonly src?: string
      }
    | {
          readonly href?: undefined
          /** Alias for `href`. */
          readonly src: string
      }

export type LinkAttributes = ViewAttributes & LinkDestination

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

/** A page number from an internal destination. */
export interface PageReferenceProps {
    /** The destination node's `id`. */
    readonly target: string
    /** Defaults to the destination page's numbering format. */
    readonly format?: PageNumberFormat
}

/** A linked row for a table of contents. */
export interface TocEntryProps extends ViewAttributes, PageReferenceProps {
    readonly label: string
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

/** The attributes of a note. */
export interface NoteAttributes {
    /** The title above the text, often who wrote it. */
    readonly title?: string
    /**
     * The color of the icon and of the window with the text: a CSS color
     * without transparency, such as `#fde68a`. Default is a yellow.
     */
    readonly color?: string
    /**
     * When the note was written, as a `Date` or an ISO 8601 string. There is
     * no default, so the same document always gives the same bytes.
     */
    readonly date?: Date | string
}

/** A note with its text. */
export interface NoteProps<TNode> extends NoteAttributes {
    /** The text: strings and numbers, with `{'\n'}` for a new line. */
    readonly children?: TNode
}

export interface ImageAttributes extends BoxAttributes, NavigationAttributes {
    /**
     * The image file as bytes or as a base64 `data:` URL, such as the one
     * that Vite makes of `./photo.jpg?inline`: PNG, JPEG, GIF (first frame)
     * or WebP. `file('photo.jpg')` reads a file of your project. A string is
     * never read as a path, and nothing is fetched.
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
    /**
     * Sets running markers where the image starts, like `marker` on a
     * `View`: `<Marker name="section" />` in a header or footer shows the
     * value on every page.
     */
    readonly marker?: MarkerAssignment | readonly MarkerAssignment[]
}

export interface SvgAttributes extends BoxAttributes, NavigationAttributes {
    /**
     * SVG markup as a string, the bytes of an `.svg` file, or a `data:` URL
     * with either. `file('logo.svg')` reads a file of your project.
     * RentnerPDF never loads files or URLs that an SVG references:
     * raster images inside must be `data:` URLs, and text uses the engine's
     * fonts.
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
    /**
     * Sets running markers where the SVG starts, like `marker` on a
     * `View`: `<Marker name="section" />` in a header or footer shows the
     * value on every page.
     */
    readonly marker?: MarkerAssignment | readonly MarkerAssignment[]
}

/** What a QR code holds and how it looks. */
export interface QrCodeProps extends Omit<SvgAttributes, 'src' | 'alt'> {
    /** The text that a scanner gets, for example `https://example.com`. */
    readonly value: string
    /**
     * Says for people who cannot see the code what it is for or where it
     * leads. The default is the `value`, or `QR code` for a value that is
     * not for reading aloud: over 200 characters, several lines, or the
     * access to a Wi-Fi network. `""` marks a decoration.
     */
    readonly alt?: string
    /**
     * How much of the code can be covered or damaged: about 7 % (`L`), 15 %
     * (`M`, the default), 25 % (`Q`) or 30 % (`H`). More makes a code with
     * more and smaller squares.
     */
    readonly errorCorrection?: QrErrorCorrection
    /**
     * The light margin of four squares around the code, which scanners need,
     * is part of it. `false` leaves it out for a place that is light anyway.
     */
    readonly quietZone?: boolean
}

/** What the box of every form field takes. Its `label` describes it. */
export type FieldAttributes = Omit<
    ViewAttributes,
    'role' | 'alt' | 'start' | 'background'
>

/** Classes for the parts around a form field. */
export interface FieldClassNames {
    /**
     * The box with the label and the field: its margin, its place in a grid
     * or, with `flex-row`, a label at the side.
     */
    readonly root?: string
    /** The text of the label. */
    readonly label?: string
}

/** How the label of a form field is drawn. */
export interface FieldLabelAttributes {
    /**
     * Draws no label, for a layout with a text of its own. Screen readers
     * still say the label, and readers show it as a hint.
     */
    readonly hideLabel?: boolean
    /**
     * Classes for the label and the box around both, while `className`
     * styles the field itself.
     */
    readonly classNames?: FieldClassNames
}

type FieldOf<Type extends Field['type']> = Omit<
    Extract<Field, { type: Type }>,
    'type'
>

/** The properties of a `TextField`. */
export interface TextFieldProps
    extends FieldAttributes, FieldLabelAttributes, FieldOf<'text'> {}

/** The properties of a `CheckboxField`. */
export interface CheckboxFieldProps
    extends FieldAttributes, FieldLabelAttributes, FieldOf<'checkbox'> {}

/** The properties of a `RadioField` that is a group of choices. */
export interface RadioGroupProps
    extends
        FieldAttributes,
        FieldLabelAttributes,
        Pick<FieldOf<'radio'>, 'name' | 'required' | 'readOnly'> {
    /** Says what to choose. It is drawn above the choices. */
    readonly label: string
    /** The choices: texts, or objects with the `value` for the data and a `label`. */
    readonly options: readonly FieldOption[]
    /** The value of the choice that is selected at first. */
    readonly value?: string
    readonly checked?: undefined
    readonly groupLabel?: undefined
}

/** The properties of a `RadioField` that is one choice, for a layout of your own. */
export interface RadioChoiceProps
    extends FieldAttributes, FieldLabelAttributes, FieldOf<'radio'> {
    readonly options?: undefined
}

/** The properties of a `RadioField`: with `options`, it is a whole group. */
export type RadioFieldProps = RadioGroupProps | RadioChoiceProps

/** The properties of a `SelectField`. */
export interface SelectFieldProps
    extends FieldAttributes, FieldLabelAttributes, FieldOf<'select'> {}

/** The properties of a `ListField`. */
export interface ListFieldProps
    extends FieldAttributes, FieldLabelAttributes, FieldOf<'list'> {}

/** The properties of a `ButtonField`. */
export interface ButtonFieldProps<TNode>
    extends FieldAttributes, FieldOf<'button'> {
    /** What the button shows instead of its `label`. */
    readonly children?: TNode
}

/** A form field of any `type` with its label, for `formField()`. */
export type FormFieldAttributes =
    | ({ readonly type: 'text' } & TextFieldProps)
    | ({ readonly type: 'checkbox' } & CheckboxFieldProps)
    | ({ readonly type: 'radio' } & RadioFieldProps)
    | ({ readonly type: 'select' } & SelectFieldProps)
    | ({ readonly type: 'list' } & ListFieldProps)
    | ({ readonly type: 'button' } & Omit<ButtonFieldProps<never>, 'children'>)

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

/** `RunningTotals` with one `label` for both rows; a label per row wins. */
export interface LabeledRunningTotals extends Partial<RunningTotals> {
    /** Label of both rows, for example `Subtotal`. */
    readonly label: string
}

/** The label of both running-total rows, or their labels and classes. */
export type RunningTotalsInput = string | LabeledRunningTotals | RunningTotals

/**
 * Props of both element and data-driven tables; `marker` sets running
 * markers where the table starts.
 */
export interface TableBaseAttributes extends Omit<
    ViewAttributes,
    'role' | 'alt' | 'start' | 'background'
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
     * `sum` columns at every page break of the table: `"Subtotal"` labels
     * both rows, and an object takes `label` or a label per row, and
     * `className`.
     */
    readonly runningTotals?: RunningTotalsInput
    /**
     * Lets a body row taller than the space left on a page split across
     * pages: its cells' content breaks like a block's, and the row
     * continues below the repeated header rows. Rows with
     * `break-inside-avoid` stay whole when they fit on a page; rows joined
     * by `rowSpan` never split. Default `false`: such a row moves to the
     * next page whole.
     */
    readonly splitRows?: boolean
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

/**
 * What every column of a data-driven table has. `Row` is the type of the
 * rows and `TCell` what `cell` returns: a `Cell` element, or with the
 * factories a `cell()` node.
 */
export interface TableColumnBase<
    Key extends string,
    Row = unknown,
    TCell = never,
> {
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
    /**
     * Renders the column's body cells with content of their own: called
     * with every item of `data` and its index there, it returns a `Cell`
     * (`null` or `undefined` keeps the plain cell). The cell gets the
     * table's `cellClassName` and the column's `className` before its own
     * classes; without children it shows the column's value, so
     * `(row) => <Cell className={row.late ? 'text-red-700' : undefined} />`
     * only restyles it. `colSpan`, `rowSpan` and `value` are not allowed.
     */
    readonly cell?: (row: Row, index: number) => TCell
}

/** A text column: strings, and numbers written with `String()`. */
export interface TextTableColumn<
    Key extends string,
    Row = unknown,
    TCell = never,
> extends TableColumnBase<Key, Row, TCell> {
    readonly sum?: false
    readonly format?: undefined
}

/**
 * A number column of integers in minor units (cents): written with
 * `format`, added up with `sum` in running totals and the totals row.
 */
export interface NumberTableColumn<
    Key extends string,
    Row = unknown,
    TCell = never,
> extends TableColumnBase<Key, Row, TCell> {
    /** Add the column's values in the running totals and the totals row. */
    readonly sum?: boolean
    /** How the values and sums are written, for example `1.234,56 €`. */
    readonly format?: NumberFormat
}

/** Plain columns can be reused with any rows whose keys and cell types match. */
type TableColumnRow<Row, TCell> = [TCell] extends [never] ? unknown : Row

/**
 * A column of `<Table data columns>`: which property of the rows it shows,
 * its header, width, alignment and classes. Columns with `format` or
 * `sum` hold numbers in integer minor units; the others show text. `cell`
 * renders a column's cells with content of their own. Supply the cell's
 * return type as the second type argument when annotating such columns.
 *
 * ```ts
 * const columns = [
 *     { key: 'name', header: 'Item', width: '1fr' },
 *     { key: 'amountCents', header: 'Amount', align: 'right', sum: true,
 *       format: { minorUnits: 2, decimal: ',', group: '.', suffix: ' €' } },
 * ] satisfies TableColumn<Item>[]
 * ```
 */
export type TableColumn<
    Row extends object = Record<string, TableCellValue>,
    TCell = never,
> = {
    [Key in TableColumnKey<Row>]: [Row[Key]] extends [number | null | undefined]
        ? NumberTableColumn<Key, TableColumnRow<Row, TCell>, TCell>
        : TextTableColumn<Key, TableColumnRow<Row, TCell>, TCell>
}[TableColumnKey<Row>]

/** What the `cell` of a data table column returns with the factories. */
export type TableCellInput = ({ t: 'cell' } & CellNodeInput) | null | undefined

/**
 * A data table column without its row type, as the factories and
 * components handle it.
 */
export interface UntypedTableColumn<
    TCell = TableCellInput,
> extends TableColumnBase<string, object, TCell> {
    readonly sum?: boolean
    readonly format?: NumberFormat
}

/**
 * A data-driven table (D-09): one row per item of `data`, one cell per
 * column. The rows travel to the engine as columns of compact data and are
 * laid out like `Row`/`Cell` tables, with repeated header rows, zebra rows
 * (`rowClassName="odd:bg-gray-50"`), running totals and a totals row.
 * Element rows mix in: header rows above the columns' header row, body
 * rows where their `before` says, footer rows below the totals row.
 */
export interface DataTableAttributes<
    Row extends object,
    TCell = TableCellInput,
> extends TableBaseAttributes {
    /** The rows: objects whose `key` properties the columns show. */
    readonly data: readonly Row[]
    /** The columns, typed with `satisfies TableColumn<Row>[]`. */
    readonly columns: readonly TableColumn<Row, TCell>[]
    /** Classes of every body row; `odd:`/`even:` count the body rows. */
    readonly rowClassName?: string
    /** Classes of the header row built from the columns' `header`s. */
    readonly headerClassName?: string
    /**
     * A totals row after the body rows: the label over the columns before
     * the first `sum` column, then the total of every `sum` column.
     * `"Total"` is its label; an object takes `label` and `className`.
     */
    readonly totals?: string | TableTotals
}

export interface RowAttributes
    extends BoxAttributes, DatasetAttributes, BackgroundAttributes {
    /** A header row: first in the table and repeated on every page. */
    readonly header?: boolean
    /** A footer row: last in the table and repeated on every page. */
    readonly footer?: boolean
    /**
     * Data tables: a body row goes before the item of `data` with this
     * index (`data.length` or none: after the last one). Rows with the
     * same place keep their order; `odd:`/`even:` count them with the data
     * rows, and their `value` cells add to the sums.
     */
    readonly before?: number
}

export interface CellAttributes
    extends BoxAttributes, DatasetAttributes, BackgroundAttributes {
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
    /**
     * Embeds the XML of an invoice from `createInvoice()` and supplies the
     * invoice to its components: `eInvoice={invoice}` with the profile
     * `EN 16931`, or `eInvoice={{ invoice, profile: 'XRECHNUNG' }}`.
     * @experimental
     */
    readonly eInvoice?: Invoice | EInvoiceOptions
    /** `Page` elements. */
    readonly children?: TNode
}

export interface PageProps<TNode>
    extends PageAttributes, PageRegionProps<TNode> {
    /**
     * Content elements such as `View`, `Text`, `Table`, `Link`, `Anchor` and
     * `TocEntry`, and the page's `Header` and `Footer`.
     */
    readonly children?: TNode
}

export interface ViewProps<TNode> extends ViewAttributes {
    /** Content elements such as `View`, `Text`, `Table`, `Link`, `Anchor` and `TocEntry`. */
    readonly children?: TNode
}

export interface ListProps<TNode> extends ListAttributes {
    /** `ListItem` elements. */
    readonly children?: TNode
}

export type ListItemProps<TNode> = ListItemAttributes & {
    /**
     * Text or content elements, also mixed: `Clean these parts: <List>…</List>`.
     * Next to strings or numbers, `Text` and `Link` belong to that text;
     * otherwise each `Text` is a paragraph.
     */
    readonly children?: TNode
}

/** The pages a `Header` or `Footer` with `on` is for. */
export type PageVariantName = 'first' | 'odd' | 'even' | 'last'

export interface HeaderProps<TNode> extends ViewProps<TNode> {
    /**
     * Only for these pages: the first page of its `Page`, odd or even pages
     * of the document, or the last page (where the content ends). Every
     * page takes the header for `last`, `first`, `odd`/`even`, then the one
     * without `on`. Without children, these pages have no header.
     */
    readonly on?: PageVariantName
}

export interface FooterProps<TNode> extends ViewProps<TNode> {
    /**
     * Only for these pages: the first page of its `Page`, odd or even pages
     * of the document, or the last page (where the content ends). Every
     * page takes the footer for `last`, `first`, `odd`/`even`, then the one
     * without `on`. Without children, these pages have no footer.
     */
    readonly on?: PageVariantName
}

export interface TableProps<TNode> extends TableAttributes {
    /** `Row` elements; header rows come first and footer rows last. */
    readonly children?: TNode
}

export interface DataTableProps<
    Row extends object,
    TNode = unknown,
> extends DataTableAttributes<Row, TNode> {
    /**
     * `Row` elements mixed into the rows from `data`: header rows, body
     * rows placed with `before`, and footer rows.
     */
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

/** An SVG has no children; its content is `src`. */
export type SvgProps = SvgAttributes

/** A page break takes no props. */
export type PageBreakProps = Record<never, never>

export type LinkProps<TNode> = LinkAttributes & {
    /** Clickable boxes, or text and nested `Text` runs inside a paragraph. */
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
     * Strings, numbers, nested `Text` and `Link` runs, a `Note`, and the
     * placeholders `PageNumber`, `PageReference`, `TotalPages` and `Marker`. Inline runs
     * use text styles, `lang`, and the roles `span`, `strong`, `em`, and
     * `code`. Paragraph properties belong on the outer `Text`.
     */
    readonly children?: TNode
}
