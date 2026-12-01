// The output corpus: documents written with the public JSX API. Their
// IR is committed as `fixtures/documents/<name>.json`, with the image files
// of a document listed in `<name>.assets.json` (`bun run fixtures:generate`),
// for the Rust snapshot, visual and determinism suites. The columnar channel
// of data tables is committed as `fixtures/channel/<name>.<buffer>`. Every
// corpus engine reads the corpus theme (`fixtures/themes/corpus.json`).
import { Accessibility } from './documents/accessibility.tsx'
import { DataTable } from './documents/data-table.tsx'
import { Din5008Letter } from './documents/din5008-letter.tsx'
import { FlexGrid } from './documents/flex-grid.tsx'
import { Graphics } from './documents/graphics.tsx'
import { LineBreaking } from './documents/line-breaking.tsx'
import { Navigation } from './documents/navigation.tsx'
import { PageSizes } from './documents/page-sizes.tsx'
import { PageTemplates } from './documents/page-templates.tsx'
import { Pagination } from './documents/pagination.tsx'
import { Tables } from './documents/tables.tsx'
import { Themes } from './documents/themes.tsx'
import { Typography } from './documents/typography.tsx'
import type { CorpusDocument } from './Types/corpus.ts'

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
        name: 'line-breaking',
        covers: 'hyphenation in de, en-US, en-GB, fr, es and it, soft hyphens with hyphens-manual/none, justification (with hyphens, in a link and a table cell), greedy, text-pretty and text-balance breaks',
        element: <LineBreaking />,
    },
    {
        name: 'flex-grid',
        covers: 'spacing, sizing, borders, flex justify/align/wrap/grow, grid tracks and spans, images',
        element: <FlexGrid />,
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
        name: 'accessibility',
        covers: 'PDF/UA-1 tagged report: headings, sections, a labelled list, a figure with alt text, a decorative image, a caption and a German quote, a table with column and row headers repeated over a page break, links, header and footer artifacts',
        element: <Accessibility />,
    },
    {
        name: 'data-table',
        covers: 'data-driven table with 10,000 rows from the columnar channel: repeated header, zebra rows, running totals on every page, totals footer, empty number cells (snapshots and baselines of selected pages)',
        element: <DataTable />,
    },
]
