import { jsx } from '../jsx-runtime.ts'
import { Fragment } from '../jsx/element.ts'
import type { PdfElement, PdfNode } from '../jsx/Types/element.types.ts'
import { host } from './host.ts'
import { listParts } from './list.ts'
import { qrCodeParts } from './qr-code.ts'
import { tocEntryParts } from './toc-entry.ts'
import type {
    AnchorProps,
    CellProps,
    DataTableProps,
    DocumentProps,
    FooterProps,
    HeaderProps,
    ImageProps,
    KeepProps,
    LinkProps,
    ListItemProps,
    ListProps,
    MarkerProps,
    NoteProps,
    PageBreakProps,
    PageNumberProps,
    PageReferenceProps,
    PageProps,
    QrCodeProps,
    SvgProps,
    RowProps,
    TableProps,
    TextProps,
    TocEntryProps,
    TotalPagesProps,
    ViewProps,
} from './Types/props.types.ts'

/** The root of every document: metadata and `Page` children. */
export const Document = /*#__PURE__*/ host<DocumentProps<PdfNode>>('Document')

/**
 * A page template: size, orientation, page box styling (`p-page` for
 * margins), a `Header` and `Footer` on every page, letterheads, `first`,
 * `odd`, `even` and `last` variants, and `numbering`. Content that does not
 * fit continues on further pages of the template.
 */
export const Page = /*#__PURE__*/ host<PageProps<PdfNode>>('Page')

/**
 * A box at the top of every page of its `Page`, or with `on` of its first,
 * last, odd or even pages. It is a child of `Page`, also in a fragment or
 * as the root of an own component; its place among the other children does
 * not matter.
 */
export const Header = /*#__PURE__*/ host<HeaderProps<PdfNode>>('Header')

/**
 * A box at the bottom of every page of its `Page`, for example with
 * `Page <PageNumber /> of <TotalPages />`; otherwise like `Header`.
 */
export const Footer = /*#__PURE__*/ host<FooterProps<PdfNode>>('Footer')

/** A generic box: block, flex or grid container. */
export const View = /*#__PURE__*/ host<ViewProps<PdfNode>>('View')

/**
 * A list of `ListItem`s with bullets, or with numbers if it is `ordered`.
 * The markers get their room in front of the items; `className` can change
 * both, for example `list-[lower-alpha] ps-8 marker:text-sky-700`.
 */
export function List(props: ListProps<PdfNode>): PdfElement {
    return jsx(View, {
        ...listParts(props, Fragment),
        children: props.children,
    })
}

/**
 * An item of a `List`: text, other elements, or both. Text between other
 * elements becomes a paragraph.
 */
export const ListItem = /*#__PURE__*/ host<ListItemProps<PdfNode>>('ListItem')

/** A paragraph of text, or an inline run inside a paragraph. */
export const Text = /*#__PURE__*/ host<TextProps<PdfNode>>('Text')

/**
 * A raster image (PNG, JPEG, GIF, WebP) from bytes or a `data:` URL, sized
 * like an HTML `<img>` with Tailwind's preflight: natural size, at most the
 * container's width, aspect ratio kept; `object-contain`/`object-cover` fit
 * it into a box with both sizes set.
 */
export const Image = /*#__PURE__*/ host<ImageProps>('Image')

/**
 * An SVG drawn as vectors, from markup or `.svg` bytes. It sizes like an
 * image: its `width`/`height` (or `viewBox`) in CSS pixels, at most the
 * container's width, aspect ratio kept. In a box of another aspect ratio it
 * follows its `preserveAspectRatio` unless `object-*` classes say otherwise.
 */
export const Svg = /*#__PURE__*/ host<SvgProps>('Svg')

/**
 * A QR code of a text, such as a link: the smallest one that holds it, drawn
 * as sharp shapes in the text color of `className`. Without a width, one
 * square measures 0.53 mm; keep at least 0.4 mm for phones.
 */
export function QrCode(props: QrCodeProps): PdfElement {
    return jsx(Svg, qrCodeParts(props))
}

/**
 * A clickable box, or a link that runs inline inside a paragraph. A
 * destination can be a `#id` or an HTTP, HTTPS, mailto or tel URI.
 */
export const Link = /*#__PURE__*/ host<LinkProps<PdfNode>>('Link')

/**
 * An invisible link target: `<Anchor id="terms" />` is where
 * `<Link href="#terms">` jumps. Any `View`, `Text`, `Image` or `Svg` can be
 * a target through its own `id` too.
 */
export const Anchor = /*#__PURE__*/ host<AnchorProps>('Anchor')

/**
 * Starts the content that follows it on a new page: an empty box with
 * `break-after-page`. At the end of the content it adds no page.
 */
export const PageBreak = /*#__PURE__*/ host<PageBreakProps>('PageBreak')

/**
 * Keeps its children together on one page when they fit on one: a box with
 * `break-inside-avoid`, plus `break-after-avoid` with `withNext`.
 */
export const Keep = /*#__PURE__*/ host<KeepProps<PdfNode>>('Keep')

/**
 * A table of `Row`s: columns sized from `columns` (`auto`, `fr`, lengths,
 * percentages) and the cells' content, split between rows across pages
 * (or inside tall rows with `splitRows`) with header and footer rows
 * repeated and optional running totals.
 *
 * With `data` and `columns` it is a data-driven table: one row per item,
 * cells rendered natively from compact column data (large tables). `Row`
 * children mix in, and a column's `cell` renders its cells as `Cell`s.
 */
export const Table = /*#__PURE__*/ host<
    TableProps<PdfNode> | DataTableProps<object, PdfNode>
>('Table') as <Row extends object>(
    props: TableProps<PdfNode> | DataTableProps<Row, PdfNode>,
) => PdfElement

/**
 * The number of the page the text is on, inside a `Text`: counted from 1
 * over the document unless a `Page` sets `numbering`.
 */
export const PageNumber = /*#__PURE__*/ host<PageNumberProps>('PageNumber')

/** The page number of an anchor or a node with an id, inside a `Text`. */
export const PageReference =
    /*#__PURE__*/ host<PageReferenceProps>('PageReference')

/** A clickable contents row with the destination's page number. */
export function TocEntry(props: TocEntryProps): PdfElement {
    const { link: linkProps, label, number, reference } = tocEntryParts(props)
    return jsx(Link, {
        ...linkProps,
        children: [
            jsx(Text, label),
            jsx(Text, { ...number, children: jsx(PageReference, reference) }),
        ],
    })
}

/**
 * The number of pages of the document (or of the page template with
 * `scope="section"`), inside a `Text`: `Page <PageNumber /> of <TotalPages />`.
 */
export const TotalPages = /*#__PURE__*/ host<TotalPagesProps>('TotalPages')

/**
 * The value of a running marker on the page, inside a `Text`, for example
 * the current chapter in a header: nodes set it with their `marker` prop.
 */
export const Marker = /*#__PURE__*/ host<MarkerProps>('Marker')

/**
 * A comment for the reader of the PDF: an icon that opens a window with the
 * text. It takes no space. In a `Text` it is next to the text before it, and
 * as a child of a `Page`, a box or a `Cell` in the top right corner.
 */
export const Note = /*#__PURE__*/ host<NoteProps<PdfNode>>('Note')

/** A table row; `header` and `footer` rows repeat on every page. */
export const Row = /*#__PURE__*/ host<RowProps<PdfNode>>('Row')

/**
 * A table cell spanning `colSpan` columns and `rowSpan` rows. Strings and
 * numbers become its text; `value` cells show a number in minor units.
 */
export const Cell = /*#__PURE__*/ host<CellProps<PdfNode>>('Cell')
