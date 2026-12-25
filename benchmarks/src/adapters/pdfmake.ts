import { createRequire } from 'node:module'
import type {
    Content,
    TDocumentDefinitions,
    TableCell,
} from 'pdfmake/interfaces'
import { reportPageLabel } from '../lib/text-report.ts'
import type { InvoiceView } from '../scenarios/Types/invoice-view.types.ts'
import type { ReportData } from '../scenarios/Types/report.types.ts'
import { ledgerCells, ledgerLayout } from '../lib/ledger.ts'
import { chartLayout, chartSvg } from '../scenarios/charts.ts'
import type {
    CatalogCell,
    ChartsScenario,
    ImagesScenario,
    Scenario,
    TableScenario,
} from '../scenarios/Types/scenario.types.ts'
import type { Adapter } from './Types/adapter.types.ts'

// pdfmake's server build is CommonJS and exports an instance, so it is loaded
// with require(); a namespace import would not expose its methods in Node.
const pdfmake: typeof import('pdfmake') = createRequire(import.meta.url)(
    'pdfmake',
)

const muted = '#6b7280'

function percentWidths(view: InvoiceView): string[] {
    const total = view.columns.reduce((sum, column) => sum + column.weight, 0)
    return view.columns.map(
        (column) => `${((column.weight / total) * 100).toFixed(2)}%`,
    )
}

function row(view: InvoiceView, values: readonly string[]): TableCell[] {
    return view.columns.map((column, index) => ({
        text: values[index] ?? '',
        alignment: column.align,
    }))
}

function invoiceDocument(
    view: InvoiceView,
    logoDataUrl: string,
): TDocumentDefinitions {
    const content: Content[] = [
        {
            columns: [
                { image: 'logo', width: 120, height: 36 },
                {
                    alignment: 'right',
                    stack: view.supplierLines.map((line, index) => ({
                        text: line,
                        bold: index === 0,
                    })),
                },
            ],
            margin: [0, 0, 0, 28],
        },
        {
            text: view.senderLine,
            fontSize: 7,
            color: muted,
            margin: [0, 0, 0, 6],
        },
        {
            columns: [
                { stack: [...view.recipientLines] },
                {
                    width: 'auto',
                    layout: 'noBorders',
                    table: {
                        body: view.meta.map(([label, value]) => [
                            { text: label, color: muted },
                            value,
                        ]),
                    },
                },
            ],
            margin: [0, 0, 0, 24],
        },
        {
            text: view.title,
            fontSize: 16,
            bold: true,
            margin: [0, 0, 0, 12],
        },
        {
            table: {
                headerRows: 1,
                widths: percentWidths(view),
                body: [
                    view.columns.map((column) => ({
                        text: column.header,
                        alignment: column.align,
                        bold: true,
                    })),
                    ...view.rows.map((values) => row(view, values)),
                ],
            },
            layout: {
                hLineWidth: (index) => (index === 1 ? 1 : 0),
                vLineWidth: () => 0,
                fillColor: (index) =>
                    index > 0 && index % 2 === 0 ? '#f3f4f6' : null,
            },
        },
        {
            columns: [
                { width: '*', text: '' },
                {
                    width: 200,
                    layout: 'noBorders',
                    table: {
                        widths: ['*', 'auto'],
                        body: view.totals.map(([label, value], index) => {
                            const bold = index === view.totals.length - 1
                            return [
                                { text: label, bold },
                                { text: value, bold, alignment: 'right' },
                            ]
                        }),
                    },
                },
            ],
            margin: [0, 10, 0, 0],
        },
    ]
    return {
        info: { title: view.title },
        pageSize: 'A4',
        pageMargins: [57, 42, 57, 64],
        defaultStyle: { font: 'Roboto', fontSize: 9 },
        images: { logo: logoDataUrl },
        content,
        footer: (currentPage, pageCount) => ({
            columns: [
                { text: view.footerLine },
                {
                    text: reportPageLabel(currentPage, pageCount),
                    alignment: 'right',
                    width: 'auto',
                },
            ],
            fontSize: 7,
            color: muted,
            margin: [57, 28, 57, 0],
        }),
    }
}

// pdfmake's lineHeight scales the font's own line height (11.72 pt for
// Roboto at 10 pt), so 1.2 gives the 14 pt lines of the other adapters.
// Chapters start on new pages. S3 has no keep-with-next: pdfmake's only way
// to keep a heading with the next block, the `pageBreakBefore` hook, re-runs
// the layout and would make S3 about six times slower.
function reportDocument(report: ReportData): TDocumentDefinitions {
    return {
        info: { title: report.title },
        pageSize: 'A4',
        pageMargins: [57, 42, 57, 64],
        defaultStyle: { font: 'Roboto', fontSize: 10, lineHeight: 1.2 },
        // The page number in the bottom margin of every page, its top at 805 pt
        // (778 pt margin top + 27 pt) as in the other libraries.
        footer: (currentPage, pageCount) => ({
            text: reportPageLabel(currentPage, pageCount),
            alignment: 'right',
            fontSize: 7,
            color: '#6b7280',
            margin: [57, 27, 57, 0],
        }),
        styles: {
            chapter: { fontSize: 18, bold: true, margin: [0, 0, 0, 12] },
            section: { fontSize: 12, bold: true, margin: [0, 10, 0, 4] },
            paragraph: { margin: [0, 0, 0, 6] },
        },
        content: report.chapters.flatMap((chapter, index): Content[] => [
            {
                text: chapter.title,
                style: 'chapter',
                ...(index > 0 ? { pageBreak: 'before' as const } : {}),
            },
            { text: chapter.intro, style: 'paragraph' },
            ...chapter.sections.flatMap((section): Content[] => [
                { text: section.heading, style: 'section' },
                ...section.paragraphs.map((paragraph): Content => ({
                    text: paragraph,
                    style: 'paragraph',
                })),
            ]),
        ]),
    }
}

function imageKey(cell: CatalogCell): string {
    return `${cell.kind}${cell.index}`
}

function dataUrl(bytes: Uint8Array, mime: string): string {
    return `data:${mime};base64,${Buffer.from(bytes).toString('base64')}`
}

// pdfmake takes in-memory images as data URLs in the `images` dictionary;
// they are built once per process, like the logo.
let catalogImages: Record<string, string> | undefined

function catalogImageUrls(scenario: ImagesScenario): Record<string, string> {
    if (catalogImages === undefined) {
        const { photos, icons } = scenario.images()
        catalogImages = Object.fromEntries([
            ...photos.map((bytes, index) => [
                `photo${index}`,
                dataUrl(bytes, 'image/jpeg'),
            ]),
            ...icons.map((bytes, index) => [
                `icon${index}`,
                dataUrl(bytes, 'image/png'),
            ]),
        ])
    }
    return catalogImages ?? {}
}

// S5: rows of fixed-width columns, a page break before each page's first row.
function catalogDocument(scenario: ImagesScenario): TDocumentDefinitions {
    const { widthPt, heightPt, columnGapPt, rowGapPt } = scenario.cell
    return {
        info: { title: 'Image catalog' },
        pageSize: 'A4',
        pageMargins: [40, 40, 40, 40],
        defaultStyle: { font: 'Roboto', fontSize: 9 },
        images: catalogImageUrls(scenario),
        content: scenario.pageRows.flatMap((rows, page) =>
            rows.map((cells, index): Content => ({
                columns: cells.map((cell) => ({
                    width: widthPt,
                    stack: [
                        {
                            image: imageKey(cell),
                            width: widthPt,
                            height: heightPt,
                        },
                        { text: cell.caption, margin: [0, 2, 0, 0] },
                    ],
                })),
                columnGap: columnGapPt,
                margin: [0, 0, 0, rowGapPt],
                ...(page > 0 && index === 0
                    ? { pageBreak: 'before' as const }
                    : {}),
            })),
        ),
    }
}

// S4: pdfmake's table with a repeated header row (`headerRows`), fixed row
// heights and zebra rows through the layout's `fillColor`. With padding 0
// above and below, `heights` is the whole row height; `verticalAlignment`
// centers the line like the other libraries.
function tableDocument(scenario: TableScenario): TDocumentDefinitions {
    const { margins, fontSize, rowHeight, cellPaddingX, columns } = ledgerLayout
    function cell(text: string, index: number, bold = false): TableCell {
        return {
            text,
            bold,
            alignment: columns[index]?.align ?? 'left',
        }
    }
    return {
        info: { title: 'Journal' },
        pageSize: 'A4',
        pageMargins: [margins.left, margins.top, margins.right, margins.bottom],
        defaultStyle: { font: 'Roboto', fontSize },
        content: [
            {
                table: {
                    headerRows: 1,
                    dontBreakRows: true,
                    widths: columns.map((column) => column.width ?? '*'),
                    heights: rowHeight,
                    body: [
                        columns.map((column, index) =>
                            cell(column.header, index, true),
                        ),
                        ...scenario.rows.map((booking) =>
                            ledgerCells(booking).map((text, index) =>
                                cell(text, index),
                            ),
                        ),
                    ],
                },
                layout: {
                    hLineWidth: () => 0,
                    vLineWidth: () => 0,
                    paddingLeft: () => cellPaddingX,
                    paddingRight: () => cellPaddingX,
                    paddingTop: () => 0,
                    paddingBottom: () => 0,
                    fillColor: (index) =>
                        index === 0
                            ? ledgerLayout.headerFill
                            : index % 2 === 1
                              ? ledgerLayout.zebraFill
                              : null,
                },
            },
        ],
    }
}

function document(
    scenario: Scenario,
    logoDataUrl: string,
): TDocumentDefinitions {
    switch (scenario.kind) {
        case 'hello':
            return helloDocument(scenario.text)
        case 'invoice':
            return invoiceDocument(scenario.view, logoDataUrl)
        case 'report':
            return reportDocument(scenario.report)
        case 'images':
            return catalogDocument(scenario)
        case 'charts':
            return chartsDocument(scenario)
        case 'typography':
            throw new Error('pdfmake does not support S6')
        case 'table':
            return tableDocument(scenario)
    }
}

function chartsDocument(scenario: ChartsScenario): TDocumentDefinitions {
    const { width, height, margin, gap, fontSize } = chartLayout
    return {
        info: { title: scenario.title },
        pageSize: 'A4',
        pageMargins: [margin, margin, margin, margin],
        defaultStyle: { font: 'Roboto', fontSize },
        content: scenario.pageRows.map((rows, page) => ({
            ...(page === 0 ? {} : { pageBreak: 'before' as const }),
            stack: rows.map((charts) => ({
                columnGap: gap,
                marginBottom: gap,
                columns: charts.map((chart) => ({
                    width,
                    stack: [
                        { svg: chartSvg(chart), width, height },
                        { text: chart.caption },
                    ],
                })),
            })),
        })),
    }
}

function helloDocument(text: string): TDocumentDefinitions {
    return {
        info: { title: 'Hello world' },
        pageSize: 'A4',
        pageMargins: [57, 42, 57, 64],
        defaultStyle: { font: 'Roboto', fontSize: 12 },
        content: [{ text }],
    }
}

export const pdfmakeAdapter: Adapter = {
    setup: async (assets) => {
        // Fonts and images arrive as bytes, so remote and local access stay off
        // (pdfmake's documented server-side hardening).
        pdfmake.setUrlAccessPolicy(() => false)
        pdfmake.setLocalAccessPolicy(() => false)
        const regular = Buffer.from(assets.fonts.regular.bytes)
        pdfmake.setFonts({
            Roboto: {
                normal: regular,
                bold: Buffer.from(assets.fonts.bold.bytes),
                italics: regular,
                bolditalics: regular,
            },
        })
        const logoDataUrl = dataUrl(assets.logo.png, 'image/png')
        return {
            render: async (scenario) =>
                pdfmake.createPdf(document(scenario, logoDataUrl)).getBuffer(),
        }
    },
}
