import {
    Document,
    Font,
    Image,
    Page,
    Path,
    StyleSheet,
    Svg,
    Text,
    View,
    renderToBuffer,
} from '@react-pdf/renderer'
import { createElement as h, type ReactElement } from 'react'
import { reportPageLabel } from '../lib/text-report.ts'
import type { InvoiceView } from '../scenarios/Types/invoice-view.types.ts'
import type { ReportData } from '../scenarios/Types/report.types.ts'
import { ledgerCells, ledgerLayout } from '../lib/ledger.ts'
import { chartLayout } from '../scenarios/charts.ts'
import type {
    CatalogCell,
    ChartsScenario,
    ImagesScenario,
    Scenario,
    TableScenario,
} from '../scenarios/Types/scenario.types.ts'
import type { Adapter } from './Types/adapter.types.ts'

type PdfDocument = Parameters<typeof renderToBuffer>[0]

interface Logo {
    readonly src: { readonly data: Buffer; readonly format: 'png' }
    readonly width: number
    readonly height: number
}

// createElement instead of JSX keeps the harness runnable by Node's type
// stripping without a build step; JSX compiles to the same calls.
const styles = StyleSheet.create({
    page: {
        fontFamily: 'Roboto',
        fontSize: 9,
        paddingTop: 42,
        paddingHorizontal: 57,
        paddingBottom: 64,
    },
    header: {
        flexDirection: 'row',
        justifyContent: 'space-between',
        marginBottom: 28,
    },
    supplier: { textAlign: 'right' },
    bold: { fontWeight: 'bold' },
    senderLine: { fontSize: 7, color: '#6b7280', marginBottom: 6 },
    addressRow: {
        flexDirection: 'row',
        justifyContent: 'space-between',
        marginBottom: 24,
    },
    metaRow: { flexDirection: 'row', justifyContent: 'flex-end' },
    metaLabel: { width: 80, color: '#6b7280' },
    title: { fontSize: 16, fontWeight: 'bold', marginBottom: 12 },
    tableHeader: {
        flexDirection: 'row',
        borderBottomWidth: 1,
        borderBottomColor: '#111827',
        paddingVertical: 4,
        fontWeight: 'bold',
    },
    tableRow: { flexDirection: 'row', paddingVertical: 3 },
    zebra: { backgroundColor: '#f3f4f6' },
    cell: { paddingHorizontal: 3 },
    totals: { marginTop: 10, marginLeft: 'auto', width: 200 },
    totalRow: {
        flexDirection: 'row',
        justifyContent: 'space-between',
        paddingVertical: 2,
    },
    footer: {
        position: 'absolute',
        bottom: 28,
        left: 57,
        right: 57,
        flexDirection: 'row',
        justifyContent: 'space-between',
        fontSize: 7,
        color: '#6b7280',
    },
})

function cells(view: InvoiceView, values: readonly string[]): ReactElement[] {
    return view.columns.map((column, index) =>
        h(
            Text,
            {
                key: column.header,
                style: [
                    styles.cell,
                    { flex: column.weight, textAlign: column.align },
                ],
            },
            values[index] ?? '',
        ),
    )
}

function invoiceDocument(view: InvoiceView, logo: Logo): PdfDocument {
    return h(
        Document,
        { title: view.title },
        h(
            Page,
            { size: 'A4', style: styles.page },
            h(
                View,
                { style: styles.header },
                h(Image, {
                    src: logo.src,
                    style: { width: logo.width, height: logo.height },
                }),
                h(
                    View,
                    { style: styles.supplier },
                    ...view.supplierLines.map((line, index) =>
                        h(
                            Text,
                            {
                                key: line,
                                style: index === 0 ? styles.bold : {},
                            },
                            line,
                        ),
                    ),
                ),
            ),
            h(Text, { style: styles.senderLine }, view.senderLine),
            h(
                View,
                { style: styles.addressRow },
                h(
                    View,
                    null,
                    ...view.recipientLines.map((line) =>
                        h(Text, { key: line }, line),
                    ),
                ),
                h(
                    View,
                    null,
                    ...view.meta.map(([label, value]) =>
                        h(
                            View,
                            { key: label, style: styles.metaRow },
                            h(Text, { style: styles.metaLabel }, label),
                            h(Text, null, value),
                        ),
                    ),
                ),
            ),
            h(Text, { style: styles.title }, view.title),
            h(
                View,
                { style: styles.tableHeader },
                ...cells(
                    view,
                    view.columns.map((column) => column.header),
                ),
            ),
            ...view.rows.map((row, index) =>
                h(
                    View,
                    {
                        key: row[0],
                        style:
                            index % 2 === 1
                                ? [styles.tableRow, styles.zebra]
                                : styles.tableRow,
                        wrap: false,
                    },
                    ...cells(view, row),
                ),
            ),
            h(
                View,
                { style: styles.totals },
                ...view.totals.map(([label, value], index) =>
                    h(
                        View,
                        {
                            key: label,
                            style:
                                index === view.totals.length - 1
                                    ? [styles.totalRow, styles.bold]
                                    : styles.totalRow,
                        },
                        h(Text, null, label),
                        h(Text, null, value),
                    ),
                ),
            ),
            h(
                View,
                { style: styles.footer, fixed: true },
                h(Text, null, view.footerLine),
                h(Text, {
                    render: ({ pageNumber, totalPages }) =>
                        reportPageLabel(pageNumber, totalPages),
                }),
            ),
        ),
    )
}

const reportStyles = StyleSheet.create({
    page: {
        fontFamily: 'Roboto',
        fontSize: 10,
        lineHeight: 1.4,
        paddingTop: 42,
        paddingHorizontal: 57,
        paddingBottom: 64,
    },
    chapter: {
        fontSize: 18,
        lineHeight: 24 / 18,
        fontWeight: 'bold',
        marginBottom: 12,
    },
    section: {
        fontSize: 12,
        lineHeight: 16 / 12,
        fontWeight: 'bold',
        paddingTop: 10,
        marginBottom: 4,
    },
    paragraph: { marginBottom: 6 },
    // The page number's top at 805 pt, as in the other libraries (27 pt
    // below the 64 pt bottom margin's top). React-PDF 4.9.2 fails on a
    // `render` text positioned with `bottom` ("unsupported number"), so it
    // is placed from the top.
    footer: {
        position: 'absolute',
        top: 805,
        left: 57,
        right: 57,
        fontSize: 7,
        lineHeight: 9 / 7,
        textAlign: 'right',
        color: '#6b7280',
    },
})

// Chapters start on new pages (`break`); like the other adapters, S3 has no
// keep-with-next for headings.
function reportDocument(report: ReportData): PdfDocument {
    return h(
        Document,
        { title: report.title },
        h(
            Page,
            { size: 'A4', style: reportStyles.page },
            ...report.chapters.flatMap((chapter, index) => [
                h(
                    Text,
                    {
                        key: chapter.title,
                        style: reportStyles.chapter,
                        break: index > 0,
                    },
                    chapter.title,
                ),
                h(
                    Text,
                    {
                        key: `${chapter.title} intro`,
                        style: reportStyles.paragraph,
                    },
                    chapter.intro,
                ),
                ...chapter.sections.flatMap((section) => [
                    h(
                        Text,
                        {
                            key: section.heading,
                            style: reportStyles.section,
                        },
                        section.heading,
                    ),
                    ...section.paragraphs.map((paragraph, paragraphIndex) =>
                        h(
                            Text,
                            {
                                key: `${section.heading} ${paragraphIndex}`,
                                style: reportStyles.paragraph,
                            },
                            paragraph,
                        ),
                    ),
                ]),
            ]),
            // The page number in the bottom margin of every page.
            h(Text, {
                key: 'footer',
                fixed: true,
                style: reportStyles.footer,
                render: ({ pageNumber, totalPages }) =>
                    reportPageLabel(pageNumber, totalPages),
            }),
        ),
    )
}

interface ImageSource {
    readonly data: Buffer
    readonly format: 'jpg' | 'png'
}

// React-PDF takes in-memory images as `{ data, format }`; the Buffers are
// built once per process, like the logo.
let catalogSources: Map<string, ImageSource> | undefined

function catalogSource(
    scenario: ImagesScenario,
    cell: CatalogCell,
): ImageSource | undefined {
    if (catalogSources === undefined) {
        const { photos, icons } = scenario.images()
        catalogSources = new Map([
            ...photos.map((bytes, index): [string, ImageSource] => [
                `photo${index}`,
                { data: Buffer.from(bytes), format: 'jpg' },
            ]),
            ...icons.map((bytes, index): [string, ImageSource] => [
                `icon${index}`,
                { data: Buffer.from(bytes), format: 'png' },
            ]),
        ])
    }
    return catalogSources.get(`${cell.kind}${cell.index}`)
}

// S5: one page per twelve cells, rows of fixed-width views.
function catalogDocument(scenario: ImagesScenario): PdfDocument {
    const { widthPt, heightPt, columnGapPt, rowGapPt } = scenario.cell
    return h(
        Document,
        { title: 'Image catalog' },
        scenario.pageRows.map((rows, page) =>
            h(
                Page,
                {
                    key: page,
                    size: 'A4',
                    style: { padding: 40, fontFamily: 'Roboto', fontSize: 9 },
                },
                rows.map((row, index) =>
                    h(
                        View,
                        {
                            key: index,
                            style: {
                                flexDirection: 'row',
                                marginBottom: rowGapPt,
                            },
                        },
                        row.map((cell, column) => {
                            const src = catalogSource(scenario, cell)
                            return h(
                                View,
                                {
                                    key: cell.caption,
                                    style: {
                                        width: widthPt,
                                        marginLeft:
                                            column > 0 ? columnGapPt : 0,
                                    },
                                },
                                src === undefined
                                    ? null
                                    : h(Image, {
                                          src,
                                          style: {
                                              width: widthPt,
                                              height: heightPt,
                                          },
                                      }),
                                h(
                                    Text,
                                    { style: { marginTop: 2 } },
                                    cell.caption,
                                ),
                            )
                        }),
                    ),
                ),
            ),
        ),
    )
}

function document(scenario: Scenario, logo: Logo): PdfDocument {
    switch (scenario.kind) {
        case 'hello':
            return helloDocument(scenario.text)
        case 'invoice':
            return invoiceDocument(scenario.view, logo)
        case 'report':
            return reportDocument(scenario.report)
        case 'images':
            return catalogDocument(scenario)
        case 'charts':
            return chartsDocument(scenario)
        case 'typography':
            throw new Error('React-PDF does not support S6')
        case 'table':
            return tableDocument(scenario)
    }
}

function chartsDocument(scenario: ChartsScenario): PdfDocument {
    const { width, height, margin, gap, captionHeight, fontSize } = chartLayout
    return h(
        Document,
        { title: scenario.title },
        ...scenario.pageRows.map((rows, page) =>
            h(
                Page,
                {
                    key: page,
                    size: 'A4',
                    style: { padding: margin, fontFamily: 'Roboto', fontSize },
                },
                ...rows.map((row, index) =>
                    h(
                        View,
                        {
                            key: index,
                            style: {
                                flexDirection: 'row',
                                gap,
                                marginBottom: gap,
                            },
                        },
                        ...row.map((chart) =>
                            h(
                                View,
                                { key: chart.caption, style: { width } },
                                h(
                                    Svg,
                                    {
                                        width,
                                        height,
                                        viewBox: `0 0 ${width} ${height}`,
                                    },
                                    ...chart.traces.map((trace) =>
                                        h(Path, {
                                            key: trace.d,
                                            ...trace,
                                            fill: 'none',
                                        }),
                                    ),
                                ),
                                h(
                                    Text,
                                    { style: { height: captionHeight } },
                                    chart.caption,
                                ),
                            ),
                        ),
                    ),
                ),
            ),
        ),
    )
}

function helloDocument(text: string): PdfDocument {
    return h(
        Document,
        { title: 'Hello world' },
        h(
            Page,
            { size: 'A4', style: styles.page },
            h(Text, { style: { fontSize: 12 } }, text),
        ),
    )
}

// S4: React-PDF has no table component; its documented pattern is rows of
// `View`s with `flexDirection: 'row'`. The header row is `fixed`, so it
// repeats on every page; rows do not `wrap`, so they move to the next page
// whole; zebra rows get a background.
const ledgerStyles = StyleSheet.create({
    page: {
        fontFamily: 'Roboto',
        fontSize: ledgerLayout.fontSize,
        paddingTop: ledgerLayout.margins.top,
        paddingRight: ledgerLayout.margins.right,
        paddingBottom: ledgerLayout.margins.bottom,
        paddingLeft: ledgerLayout.margins.left,
    },
    row: {
        flexDirection: 'row',
        alignItems: 'center',
        height: ledgerLayout.rowHeight,
    },
    header: { backgroundColor: ledgerLayout.headerFill, fontWeight: 'bold' },
    zebra: { backgroundColor: ledgerLayout.zebraFill },
})

const ledgerCellStyles = ledgerLayout.columns.map((column) => ({
    paddingHorizontal: ledgerLayout.cellPaddingX,
    textAlign: column.align,
    ...(column.width === null ? { flex: 1 } : { width: column.width }),
}))

function ledgerRow(
    values: readonly string[],
    style: (typeof ledgerStyles)[keyof typeof ledgerStyles][],
    extra: { key?: number; fixed?: boolean },
): ReactElement {
    return h(
        View,
        { ...extra, wrap: false, style: [ledgerStyles.row, ...style] },
        ...values.map((value, index) =>
            h(Text, { key: index, style: ledgerCellStyles[index] }, value),
        ),
    )
}

function tableDocument(scenario: TableScenario): PdfDocument {
    return h(
        Document,
        { title: 'Journal' },
        h(
            Page,
            { size: 'A4', style: ledgerStyles.page },
            ledgerRow(
                ledgerLayout.columns.map((column) => column.header),
                [ledgerStyles.header],
                { fixed: true },
            ),
            ...scenario.rows.map((row, index) =>
                ledgerRow(
                    ledgerCells(row),
                    index % 2 === 0 ? [ledgerStyles.zebra] : [],
                    { key: index },
                ),
            ),
        ),
    )
}

export const reactPdfAdapter: Adapter = {
    setup: async (assets) => {
        Font.register({
            family: 'Roboto',
            fonts: [
                { src: assets.fonts.regular.path, fontWeight: 'normal' },
                { src: assets.fonts.bold.path, fontWeight: 'bold' },
            ],
        })
        // React-PDF hyphenates English words by default; the other libraries
        // do not, so S3 would not print the same lines (fairness rule 1).
        Font.registerHyphenationCallback((word) => [word])
        const logo: Logo = {
            src: { data: Buffer.from(assets.logo.png), format: 'png' },
            width: assets.logo.widthPt,
            height: assets.logo.heightPt,
        }
        return {
            render: async (scenario) =>
                renderToBuffer(document(scenario, logo)),
        }
    },
}
