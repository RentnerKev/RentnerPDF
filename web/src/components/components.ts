import type { PdfElement, PdfNode } from '../jsx/Types/element.ts'
import { host } from './host.ts'
import type {
    AnchorProps,
    CellProps,
    DataTableProps,
    DocumentProps,
    ImageProps,
    KeepProps,
    LinkProps,
    PageBreakProps,
    PageProps,
    SvgProps,
    RowProps,
    TableProps,
    TextProps,
    ViewProps,
} from './Types/props.ts'

/** The root of every document: metadata and `Page` children. */
export const Document = host<DocumentProps<PdfNode>>('Document')

/** A page: size, orientation and page box styling (`p-page` for margins). */
export const Page = host<PageProps<PdfNode>>('Page')

/** A generic box: block, flex or grid container. */
export const View = host<ViewProps<PdfNode>>('View')

/** A paragraph of text; its string and number children are concatenated. */
export const Text = host<TextProps<PdfNode>>('Text')

/**
 * A raster image from bytes (PNG, JPEG, GIF, WebP), sized like an HTML
 * `<img>` with Tailwind's preflight: natural size, at most the container's
 * width, aspect ratio kept; `object-contain`/`object-cover` fit it into a
 * box with both sizes set.
 */
export const Image = host<ImageProps>('Image')

/**
 * An SVG drawn as vectors, from markup or `.svg` bytes. It sizes like an
 * image: its `width`/`height` (or `viewBox`) in CSS pixels, at most the
 * container's width, aspect ratio kept. In a box of another aspect ratio it
 * follows its `preserveAspectRatio` unless `object-*` classes say otherwise.
 */
export const Svg = host<SvgProps>('Svg')

/**
 * A clickable box around its children (a `View` with `href`): `#id` jumps
 * to the node with that `id`, `https:`, `http:`, `mailto:` and `tel:` URIs
 * open in the viewer's application. Every page fragment is clickable.
 */
export const Link = host<LinkProps<PdfNode>>('Link')

/**
 * An invisible link target: `<Anchor id="terms" />` is where
 * `<Link href="#terms">` jumps. Any `View`, `Text`, `Image` or `Svg` can be
 * a target through its own `id` too.
 */
export const Anchor = host<AnchorProps>('Anchor')

/**
 * Starts the content that follows it on a new page: an empty box with
 * `break-after-page`. At the end of the content it adds no page.
 */
export const PageBreak = host<PageBreakProps>('PageBreak')

/**
 * Keeps its children together on one page when they fit on one: a box with
 * `break-inside-avoid`, plus `break-after-avoid` with `withNext`.
 */
export const Keep = host<KeepProps<PdfNode>>('Keep')

/**
 * A table of `Row`s: columns sized from `columns` (`auto`, `fr`, lengths,
 * percentages) and the cells' content, split between rows across pages
 * with header and footer rows repeated and optional running totals.
 *
 * With `data` and `columns` it is a data-driven table: one row per item,
 * cells rendered natively from compact column data (large tables).
 */
export const Table = host<TableProps<PdfNode> | DataTableProps<object>>(
    'Table',
) as <Row extends object>(
    props: TableProps<PdfNode> | DataTableProps<Row>,
) => PdfElement

/** A table row; `header` and `footer` rows repeat on every page. */
export const Row = host<RowProps<PdfNode>>('Row')

/**
 * A table cell spanning `colSpan` columns and `rowSpan` rows. Strings and
 * numbers become its text; `value` cells show a number in minor units.
 */
export const Cell = host<CellProps<PdfNode>>('Cell')
