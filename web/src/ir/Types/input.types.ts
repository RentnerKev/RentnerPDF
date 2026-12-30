// The documents the TypeScript API builds and renders. They are the IR from
// ir.generated.ts with two differences: image and SVG nodes carry their
// content in `src`, and data-driven tables their rows in `data`. Neither
// travels inside the JSON (D-06): the engine's encoder moves the content
// into separate asset buffers (`asset`) and the table cells into the
// columnar channel (`rows`, the columns' `text` and `values`). Lists are
// readonly: the encoder never changes a document.
import type {
    Attachment,
    CellNode,
    Document,
    ImageNode,
    Letterhead,
    Page,
    SvgNode,
    RowNode,
    TableColumn,
    TableNode,
    TextNode,
    ViewNode,
} from '../ir.generated.ts'
import type { FILE } from '../file-source.ts'

/** A file of your project that a render reads, made with `file('logo.png')`. */
export interface FileSource {
    readonly [FILE]: string | URL
}

/**
 * Image bytes: PNG, JPEG, GIF (first frame) or WebP. The string is a
 * `data:` URL with them in base64. No other URL is loaded, and a path only
 * inside of `file()`.
 */
export type ImageSource = string | Uint8Array | ArrayBuffer | FileSource

/**
 * SVG markup as a string, or the bytes of an `.svg` file (UTF-8). The string
 * can also be a `data:` URL with them, in base64 or percent-encoded, and
 * `file('logo.svg')` reads the file.
 */
export type SvgSource = string | Uint8Array | ArrayBuffer | FileSource

/**
 * The image behind a box: the bytes of an image or an `.svg` file, a `data:`
 * URL with them, SVG markup, or `file('paper.png')`.
 */
export type BackgroundSource = ImageSource | SvgSource

/** The bytes of a PDF file. */
export type PdfSource = Uint8Array | ArrayBuffer

/** The PDF of a letterhead: its bytes or `file('letterhead.pdf')`. */
export type LetterheadSource = PdfSource | FileSource

/**
 * The content of an attachment: bytes, `file('terms.pdf')`, or a string such
 * as invoice XML, embedded as UTF-8.
 */
export type AttachmentSource = string | Uint8Array | ArrayBuffer | FileSource

/**
 * A file embedded in the PDF with its content; the encoder replaces `src`
 * with `asset`, a buffer of its own.
 */
export type AttachmentInput = Omit<Attachment, 'asset'> & {
    readonly src: AttachmentSource
}

/**
 * A page of an existing PDF drawn behind the content of every page of a
 * `Page` template, at its own size from the top left corner; the encoder
 * replaces `src` with `asset`.
 */
export type LetterheadInput = Omit<Letterhead, 'asset'> & {
    readonly src: LetterheadSource
}

/** An image node with its bytes; the encoder replaces `src` with `asset`. */
export type ImageNodeInput = Omit<ImageNode, 'asset'> & {
    readonly src: ImageSource
}

/** An SVG node with its markup; the encoder replaces `src` with `asset`. */
export type SvgNodeInput = Omit<SvgNode, 'asset'> & {
    readonly src: SvgSource
}

/**
 * A view node whose subtree may contain image nodes with bytes; the encoder
 * replaces its `background` with the index of the buffer.
 */
export type ViewNodeInput = Omit<ViewNode, 'children' | 'background'> & {
    children?: readonly NodeInput[]
    background?: BackgroundSource
}

/** A table cell whose content may contain image nodes with bytes. */
export type CellNodeInput = Omit<CellNode, 'children' | 'background'> & {
    children?: readonly NodeInput[]
    background?: BackgroundSource
}

/** A table row of cells. */
export type RowNodeInput = Omit<RowNode, 'children' | 'background'> & {
    children?: readonly ({ t: 'cell' } & CellNodeInput)[]
    background?: BackgroundSource
}

/**
 * A table column as the TypeScript API writes it; for data tables the
 * encoder adds where its cells are in the columnar channel. Custom `cells`
 * may contain image nodes with bytes.
 */
export type TableColumnInput = Omit<
    TableColumn,
    'text' | 'values' | 'cells'
> & {
    cells?: readonly ({ t: 'cell' } & CellNodeInput)[]
}

/**
 * A table: element rows whose cells may contain image nodes with bytes,
 * or, for a data-driven table, the row objects in `data`.
 */
export type TableNodeInput = Omit<
    TableNode,
    'children' | 'columns' | 'rows'
> & {
    children?: readonly ({ t: 'row' } & RowNodeInput)[]
    columns?: readonly TableColumnInput[]
    /**
     * The rows of a data-driven table: objects whose `key` properties the
     * columns show. The encoder writes their cells to the columnar channel.
     */
    data?: readonly object[]
}

/** A content node; `t` selects the kind. */
export type NodeInput =
    | ({ t: 'view' } & ViewNodeInput)
    | ({ t: 'text' } & TextNode)
    | ({ t: 'image' } & ImageNodeInput)
    | ({ t: 'svg' } & SvgNodeInput)
    | ({ t: 'table' } & TableNodeInput)

/**
 * Header, footer and letterhead overrides for some pages of a template;
 * `null` removes the template's one on those pages.
 */
export interface PageVariantInput {
    header?: NodeInput | null
    footer?: NodeInput | null
    letterhead?: LetterheadInput | null
}

/** A page whose content, header, footer and letterheads may carry bytes. */
export type PageInput = Omit<
    Page,
    | 'children'
    | 'background'
    | 'letterhead'
    | 'header'
    | 'footer'
    | 'first'
    | 'odd'
    | 'even'
    | 'last'
> & {
    background?: BackgroundSource
    children?: readonly NodeInput[]
    letterhead?: LetterheadInput
    header?: NodeInput
    footer?: NodeInput
    first?: PageVariantInput
    odd?: PageVariantInput
    even?: PageVariantInput
    last?: PageVariantInput
}

/**
 * A document to render, as the factories and JSX build it; `v` defaults to
 * the IR version this package writes.
 */
export type DocumentInput = Omit<
    Document,
    'v' | 'pages' | 'channel' | 'attachments'
> & {
    v?: number
    pages: readonly PageInput[]
    attachments?: readonly AttachmentInput[]
}
