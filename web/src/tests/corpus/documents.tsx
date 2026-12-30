// The output corpus: documents written with the public JSX API. Their
// IR is committed as `fixtures/documents/<name>.json`, with the image files
// of a document listed in `<name>.assets.json` (`bun run fixtures:generate`),
// for the Rust snapshot, visual and determinism suites. The columnar channel
// of data tables is committed as `fixtures/channel/<name>.<buffer>`. Every
// corpus engine reads the corpus theme (`fixtures/themes/corpus.json`).
import { Accessibility } from './documents/accessibility.tsx'
import { AlignmentVisibility } from './documents/alignment-visibility.tsx'
import {
    BackgroundImages,
    TransparentBackgrounds,
} from './documents/background-images.tsx'
import { Baselines } from './documents/baselines.tsx'
import { BoxShapes } from './documents/box-shapes.tsx'
import { CollapsedBorders } from './documents/collapsed-borders.tsx'
import { Columns } from './documents/columns.tsx'
import { ContentLimits } from './documents/content-limits.tsx'
import { DataTable } from './documents/data-table.tsx'
import { Din5008Letter } from './documents/din5008-letter.tsx'
import { FacingPages } from './documents/facing-pages.tsx'
import { FlexGrid } from './documents/flex-grid.tsx'
import { Gradients, TransparentGradients } from './documents/gradients.tsx'
import { Forms } from './documents/forms.tsx'
import { Graphics } from './documents/graphics.tsx'
import { InlineText } from './documents/inline-text.tsx'
import { Navigation } from './documents/navigation.tsx'
import { Opacity } from './documents/opacity.tsx'
import { PageSizes } from './documents/page-sizes.tsx'
import { PageTemplates } from './documents/page-templates.tsx'
import { Pagination } from './documents/pagination.tsx'
import { PrintUtilities } from './documents/print-utilities.tsx'
import { QrCodes } from './documents/qr-codes.tsx'
import { S6Bidi } from './documents/s6-bidi.tsx'
import { S6ComplexScripts } from './documents/s6-complex-scripts.tsx'
import { S6Fonts } from './documents/s6-fonts.tsx'
import { Labels } from './documents/labels.tsx'
import { ListItems } from './documents/list-items.tsx'
import { InvoiceDocuments } from './documents/invoice-document.tsx'
import { Lists } from './documents/lists.tsx'
import { Notes } from './documents/notes.tsx'
import { LongTables } from './documents/long-tables.tsx'
import { LineBreaking } from './documents/s6-line-breaking.tsx'
import { Shadows } from './documents/shadows.tsx'
import { SpaceDivide } from './documents/space-divide.tsx'
import { Tables } from './documents/tables.tsx'
import { TextDecorations } from './documents/text-decorations.tsx'
import { Themes } from './documents/themes.tsx'
import { Transforms } from './documents/transforms.tsx'
import { Typography } from './documents/typography.tsx'
import { TextIndent } from './documents/text-indent.tsx'
import { TextTruncation } from './documents/text-truncation.tsx'
import { WhiteSpace } from './documents/white-space.tsx'
import type { CorpusDocument } from './Types/corpus.types.ts'

export const corpusDocuments: readonly CorpusDocument[] = [
    {
        name: 'din5008-letter',
        covers: 'invoice-like DIN 5008 letter: logo, address field, info block, items and totals as flex rows, footer',
        element: <Din5008Letter />,
    },
    {
        name: 'typography',
        covers: 'type scale, weights, italics, colors, letter spacing, case, alignment, line heights',
        element: <Typography />,
    },
    {
        name: 'flex-grid',
        covers: 'spacing, sizing, borders, flex justify/align/wrap/grow, grid tracks and spans, images',
        element: <FlexGrid />,
    },
    {
        name: 'box-shapes',
        covers: 'aspect ratios of boxes, images, flex and grid items, outlines in every style with offsets, rounded corners, clips and page breaks',
        element: <BoxShapes />,
    },
    {
        name: 'opacity',
        covers: 'opacity of whole boxes: overlapping content, outlines, clips, nested boxes, text and inline runs, images, an SVG, table rows and cells, positioned boxes, a box over a page break, a header and a whole page',
        element: <Opacity />,
    },
    {
        name: 'gradients',
        covers: 'gradients behind boxes: linear, radial and conic ones with directions, shapes, stop positions and color spaces, borders, rounded corners, table cells, inline text, a box over a page break and a page',
        element: <Gradients />,
    },
    {
        name: 'transparent-gradients',
        covers: 'gradients with transparent stops over background colors and next to a translucent border, in a faded box and in inline text',
        element: <TransparentGradients />,
    },
    {
        name: 'background-images',
        covers: 'images behind boxes: repeated in every way, sizes and places, every image format and SVGs, rounded corners and borders, a table row, a cell, a link, a header, the page, a box over a page break and a row in a data table',
        element: <BackgroundImages />,
    },
    {
        name: 'transparent-backgrounds',
        covers: 'images behind boxes with an alpha channel over colors, gradients and under borders, and in faded, turned and mirrored boxes',
        element: <TransparentBackgrounds />,
    },
    {
        name: 'transforms',
        covers: 'rotated, scaled, moved and skewed boxes with origins: nested ones, borders, corners, clips, outlines, opacity, gradients, positioned boxes, an image, a mirrored SVG, a link, table rows and cells, a box over a page break, a header and a stamp',
        element: <Transforms />,
    },
    {
        name: 'shadows',
        covers: 'shadows of every size, color and opacity, inset ones, arbitrary ones and rings with offsets: square, round, elliptical and transparent boxes, borders, gradients, opacity, transforms, clips, text, an image, a link, table cells, many equal cards, a box over a page break and one at the edge of the page',
        element: <Shadows />,
    },
    {
        name: 'columns',
        covers: 'columns: terms and conditions over several pages with balanced columns at the end, a newsletter with columns of a given width, a card, a link and a table with a repeated header that are split over columns, a picture, a heading and column breaks; in right-to-left text, in a grid, in a table cell and in the footer',
        element: <Columns />,
    },
    {
        name: 'space-divide',
        covers: 'space and lines between children: components, fragments and lists, negative and reversed space, line styles and colors, children with classes of their own, right-to-left text, grids, columns, element tables, and a list and a data table with running totals across pages',
        element: <SpaceDivide />,
    },
    {
        name: 'alignment-visibility',
        covers: 'grid items in their columns and rows: containers and single items, images, right-to-left text; safe alignment of content that is too large; invisible words, links, headings, boxes, list items, cells and rows with visible ones in them',
        element: <AlignmentVisibility />,
    },
    {
        name: 'baselines',
        covers: 'first baselines in flex and grid rows: texts of several sizes and line heights, boxes with padding, borders and boxes in them, an image, a table, wrapped, reversed and right-to-left rows, automatic margins, and a row that moves to the next page',
        element: <Baselines />,
    },
    {
        name: 'collapsed-borders',
        covers: 'tables with one line between their cells: conflicts of width, style and hidden borders, borders of rows and of the table, spanning, invisible and hidden cells, right-to-left text, a table in a flex row, and a data table over several pages with a repeated header and running totals',
        element: <CollapsedBorders />,
    },
    {
        name: 'facing-pages',
        covers: 'blank pages before left and right pages: headers, footers, backgrounds, mirrored margins, tables and page templates',
        element: <FacingPages />,
    },
    {
        name: 'content-limits',
        covers: 'minimum and maximum sizes with min, max and fit: blocks, flex rows and columns, grid items and tracks, tables, images and stretched heights',
        element: <ContentLimits />,
    },
    {
        name: 'text-indent',
        covers: 'first lines moved in and out: greedy, balanced, total-fit and justified lines, alignment, right-to-left text, percentages, inline boxes, cut lines and a paragraph across pages',
        element: <TextIndent />,
    },
    {
        name: 'text-decorations',
        covers: 'lines under, over and through texts: styles, thickness and distance, markers, nested and wrapping text, several sizes in one line, justified and right-to-left text, a cut line, a link and table cells',
        element: <TextDecorations />,
    },
    {
        name: 'pagination',
        covers: 'multi-page flow with widows/orphans, keep-with-next, avoid-inside and forced breaks',
        element: <Pagination />,
    },
    {
        name: 'tables',
        covers: 'tables: repeated header rows, zebra rows, running totals over page breaks, value cells, column and row spans, column widths, vertical alignment',
        element: <Tables />,
    },
    {
        name: 'page-sizes',
        covers: 'named and explicit page sizes, landscape, page padding and backgrounds, overflow',
        element: <PageSizes />,
    },
    {
        name: 'graphics',
        covers: 'letterhead PDF, SVG chart and seal (preserveAspectRatio, object-*), every object-fit mode and position, PNG alpha, GIF, WebP',
        element: <Graphics />,
    },
    {
        name: 'labels',
        covers: 'padding, borders, margins, rounded corners, rings and gradients of inline text: labels and keys in sentences, over lines and a page break, in each other, in a link, a list, table cells and the header, justified, cut off and from right to left',
        element: <Labels />,
    },
    {
        name: 'lists',
        covers: 'list markers: numbers, letters, symbols and texts, outside and inside, colors and fonts of their own, nested lists, items without text, a start number, right to left, and lists in a table, in columns, in a header and over a page break',
        element: <Lists />,
    },
    {
        name: 'invoice-document',
        covers: 'The pages of InvoiceDocument: the address for the window of an envelope, a logo or a letterhead, all data beside the address, a repeated header of the lines, totals that stay together, a payment code and own texts and classes, in German and English',
        element: <InvoiceDocuments />,
    },
    {
        name: 'list-items',
        covers: 'List and ListItem: bullets and numbers without a class, text next to nested lists, boxes and inline runs, room for long numbers, a gap, own markers, right to left, two columns, and a page break',
        element: <ListItems />,
    },
    {
        name: 'qr-codes',
        covers: 'QR codes: natural size, colors, quiet zone, error correction, a large code, and codes in headers, tables, rotated and cropped',
        element: <QrCodes />,
    },
    {
        name: 'forms',
        covers: 'form fields in the layout: every kind, plain and styled, on a baseline, in a grid, a table, a repeated header and a rotated box, over a page break, from right to left, and fields with a place of their own',
        element: <Forms />,
    },
    {
        name: 'notes',
        covers: 'notes in headings, justified and cut off texts, spans, a header, the corners of the page, of boxes, links and cells, several at one place, with titles, dates and colors, in a rotated box, from right to left, and after a page break',
        element: <Notes />,
    },
    {
        name: 'page-templates',
        covers: 'headers and footers with page x of y and section counts, a running chapter marker, first/even/last variants, a letterhead on the first page only, Roman numbering and a restart, a repeated table header with the page number',
        element: <PageTemplates />,
    },
    {
        name: 'navigation',
        covers: 'internal and external links, anchors, nested heading bookmarks, explicit and suppressed bookmarks, a link split across pages, creator and creation date',
        element: <Navigation />,
    },
    {
        name: 'themes',
        covers: 'design tokens from the corpus theme: app @theme colors (oklch, color-mix), a title size with paired values, a gutter narrowed by a JS override, RentnerTable tokens through the .rentner-pdf scope and @media print instead of dark :root values',
        element: <Themes />,
    },
    {
        name: 'print-utilities',
        covers: 'rounded backgrounds, borders, clips and images; dashed, dotted and double borders; overflow-hidden clips of a box, an absolute child and a box split across pages; underline, overline and line-through with propagation; numeric variants; CSS transform in SVG markup over the transform attribute',
        element: <PrintUtilities />,
    },
    {
        name: 'inline-text',
        covers: 'tagged inline runs in wrapping paragraphs: bold, italic and code runs with a background, underlined links over a line and a page break, an internal link, nested runs with their own language, size, case and letter spacing, a page number in a run, a justified paragraph, a Hebrew phrase inside a link',
        element: <InlineText />,
    },
    {
        name: 'white-space',
        covers: 'white space in plain and inline text: line feeds as line breaks by default and collapsed with whitespace-normal, a whitespace-pre block with indentation and a tab, a wrapping whitespace-pre-wrap paragraph, whitespace-nowrap labels in a narrow column, pre-wrap inline code with double spaces beside a long wrapping link',
        element: <WhiteSpace />,
    },
    {
        name: 'text-truncation',
        covers: 'truncated text: one-line product names in fixed-width cells of an element table and a data table, line-clamp in a cell, an address and a paragraph with a bold run and a link that is cut, a right-aligned label, a class on the box around a Hebrew line with the ellipsis on the left',
        element: <TextTruncation />,
    },
    // S6 typography corpus (06 – Performance): the Rust round trip test
    // extracts the text of every `s6-*` document and compares it with the
    // logical input.
    {
        name: 's6-bidi',
        covers: 'S6: Arabic and Hebrew paragraphs with numbers and mirrored brackets, RTL phrases in LTR text, text-start/end in both directions, dir auto per line, rtl:/ltr: variants and logical sides, an RTL flex row and table',
        element: <S6Bidi />,
    },
    {
        name: 's6-complex-scripts',
        covers: 'S6: Arabic with vowel marks, Hebrew points, Devanagari conjuncts and i-matra, Thai dictionary line breaks, Chinese line breaks without a leading closing punctuation',
        element: <S6ComplexScripts />,
    },
    {
        name: 's6-fonts',
        covers: 'S6: per-character fallback across scripts, font-family stacks, COLRv1 emoji sequences, one variable font at several weights and widths with font-variation-settings',
        element: <S6Fonts />,
    },
    {
        name: 's6-line-breaking',
        covers: 'S6: hyphenation in de, en-US, en-GB, fr, es and it, soft hyphens with hyphens-manual/none, justification (with hyphens, in a link and a table cell), greedy, text-pretty and text-balance breaks',
        element: <LineBreaking />,
    },
    {
        name: 'accessibility',
        covers: 'PDF/UA-1 tagged report: headings, sections, a labelled list, a figure with alt text, a decorative image, a caption and a German quote, a table with column and row headers repeated over a page break, links, header and footer artifacts',
        element: <Accessibility />,
    },
    {
        name: 'data-table',
        covers: 'data-driven table with 10,000 rows from the columnar channel: repeated header, zebra rows, running totals on every page, totals footer, empty number cells (snapshots and baselines of selected pages)',
        element: <DataTable />,
    },
    {
        name: 'long-tables',
        covers: 'long tables and page layout: mirrored margins with odd/even headers, a running marker set by an image and tables, a data table with element header, month and footer rows, custom cells (badges, red negatives, an italic note row split across pages) and running totals, an element table with split and kept-together rows',
        element: <LongTables />,
    },
]
