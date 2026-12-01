import { pathToFileURL } from 'node:url'
import type {
    CellProps,
    DataTableProps,
    DocumentProps,
    ImageProps,
    PageNumberProps,
    PageProps,
    RowProps,
    TableProps,
    TextProps,
    TotalPagesProps,
    ViewProps,
} from '../../../web/src/components/Types/props.ts'
import type {
    Component,
    PdfElement,
    PdfNode,
} from '../../../web/src/jsx/Types/element.ts'
import { ledgerLayout } from '../lib/ledger.ts'
import { localBuild, missingBuildMessage } from '../lib/local-build.ts'
import type { InvoiceView } from '../scenarios/Types/invoice-view.ts'
import type { ReportData } from '../scenarios/Types/report.ts'
import type {
    CatalogCell,
    ImagesScenario,
    LedgerRow,
    Scenario,
    TableScenario,
} from '../scenarios/Types/scenario.ts'
import type { Adapter } from './Types/adapter.ts'

/** The part of the `@rentnerkev/pdf` API the harness uses. */
interface RentnerPdf {
    createEngine(options: {
        fonts: readonly Uint8Array[]
        defaultFont?: boolean
    }): Promise<{
        render(element: PdfElement): Promise<Uint8Array>
    }>
    Document: Component<DocumentProps<PdfNode>>
    Page: Component<PageProps<PdfNode>>
    View: Component<ViewProps<PdfNode>>
    Text: Component<TextProps<PdfNode>>
    Image: Component<ImageProps>
    Table: Component<TableProps<PdfNode> | DataTableProps<LedgerRow>>
    Row: Component<RowProps<PdfNode>>
    Cell: Component<CellProps<PdfNode>>
    PageNumber: Component<PageNumberProps>
    TotalPages: Component<TotalPagesProps>
}

/** `@rentnerkev/pdf/jsx-runtime`: what the JSX transform compiles to. */
interface JsxRuntime {
    jsx<P extends object>(type: Component<P>, props: NoInfer<P>): PdfElement
}

const load = async (): Promise<{ pdf: RentnerPdf; runtime: JsxRuntime }> => {
    const build = localBuild()
    if (!build) throw new Error(missingBuildMessage)
    // The documented development override of the native loader.
    process.env.RENTNERPDF_NATIVE_LIBRARY_PATH ??= build.native
    const [pdf, runtime] = await Promise.all([
        import(pathToFileURL(build.entry).href),
        import(pathToFileURL(build.jsxRuntime).href),
    ])
    return { pdf: pdf as RentnerPdf, runtime: runtime as JsxRuntime }
}

// Idiomatic RentnerPDF: a JSX component with Tailwind classes. The harness
// runs `.ts` without a JSX transform, so it calls the automatic runtime's
// `jsx()` directly, which is what the JSX below compiles to (as the React-PDF
// adapter uses `createElement`):
//
//     <Document title="Hello world">
//         <Page size="A4" className="pt-14 px-19 pb-[64pt]">
//             <Text className="text-base">{text}</Text>
//         </Page>
//     </Document>
//
// The page padding matches the other adapters' 42/57/64 pt margins:
// pt-14 = 14 × 0.25 rem = 42 pt, px-19 = 57 pt; text-base is 12 pt.
const helloComponent = (
    { Document, Page, Text }: RentnerPdf,
    { jsx }: JsxRuntime,
): Component<{ text: string }> =>
    function Hello({ text }) {
        return jsx(Document, {
            title: 'Hello world',
            children: jsx(Page, {
                size: 'A4',
                className: 'pt-14 px-19 pb-[64pt]',
                children: jsx(Text, { className: 'text-base', children: text }),
            }),
        })
    }

// The S3 report, written as JSX (compiled to `jsx()` as above):
//
//     <Document title={report.title}>
//         <Page
//             size="A4"
//             className="pt-14 px-19 pb-[28pt] text-[10pt] leading-[14pt]"
//             footer={
//                 <Text className="pt-[27pt] text-right text-[7pt] leading-[9pt] text-gray-500">
//                     Page <PageNumber /> of <TotalPages />
//                 </Text>
//             }
//         >
//             {report.chapters.map((chapter, index) => [
//                 <Text role="h1" className={index > 0 ? `${chapterClass} break-before-page` : chapterClass}>
//                     {chapter.title}
//                 </Text>,
//                 <Text className="mb-[6pt]">{chapter.intro}</Text>,
//                 chapter.sections.map((section) => [
//                     <Text role="h2" className={sectionClass}>{section.heading}</Text>,
//                     section.paragraphs.map((paragraph) => <Text className="mb-[6pt]">{paragraph}</Text>),
//                 ]),
//             ])}
//         </Page>
//     </Document>
//
// The space above a section heading is padding, which does not collapse
// with the previous paragraph's margin, as in the other libraries. Like them,
// S3 has no keep-with-next for headings. The footer takes its space from the
// content box: 28 pt of page padding plus the footer's 36 pt keep the 64 pt
// bottom margin of the other libraries, whose footers sit in the margin.
const chapterClass = 'mb-[12pt] text-[18pt] leading-[24pt] font-bold'
const sectionClass = 'mb-[4pt] pt-[10pt] text-[12pt] leading-[16pt] font-bold'

const reportComponent = (
    { Document, Page, Text, PageNumber, TotalPages }: RentnerPdf,
    { jsx }: JsxRuntime,
): Component<{ report: ReportData }> =>
    function Report({ report }) {
        const paragraph = (text: string): PdfElement =>
            jsx(Text, { className: 'mb-[6pt]', children: text })
        return jsx(Document, {
            title: report.title,
            children: jsx(Page, {
                size: 'A4',
                className: 'pt-14 px-19 pb-[28pt] text-[10pt] leading-[14pt]',
                footer: jsx(Text, {
                    className:
                        'pt-[27pt] text-right text-[7pt] leading-[9pt] text-gray-500',
                    children: [
                        'Page ',
                        jsx(PageNumber, {}),
                        ' of ',
                        jsx(TotalPages, {}),
                    ],
                }),
                children: report.chapters.map((chapter, index) => [
                    jsx(Text, {
                        role: 'h1',
                        className:
                            index > 0
                                ? `${chapterClass} break-before-page`
                                : chapterClass,
                        children: chapter.title,
                    }),
                    paragraph(chapter.intro),
                    chapter.sections.map((section) => [
                        jsx(Text, {
                            role: 'h2',
                            className: sectionClass,
                            children: section.heading,
                        }),
                        section.paragraphs.map(paragraph),
                    ]),
                ]),
            }),
        })
    }

// The S5 catalog (compiled to `jsx()` as above). The image bytes are the
// same buffers in every render; the engine's image cache recognizes them by
// content, as it would in an application that renders the same catalog
// again (documented default behavior):
//
//     <Document title="Image catalog">
//         {scenario.pageRows.map((rows) => (
//             <Page size="A4" className="p-[40pt] text-[9pt]">
//                 {rows.map((row) => (
//                     <View className="mb-[12pt] flex flex-row gap-[15pt]">
//                         {row.map((cell) => (
//                             <View className="w-[150pt]">
//                                 <Image src={bytes(cell)} className="h-[112.5pt] w-[150pt]" />
//                                 <Text className="mt-[2pt]">{cell.caption}</Text>
//                             </View>
//                         ))}
//                     </View>
//                 ))}
//             </Page>
//         ))}
//     </Document>
const catalogComponent = (
    { Document, Page, Text, View, Image }: RentnerPdf,
    { jsx }: JsxRuntime,
): Component<{ scenario: ImagesScenario }> =>
    function Catalog({ scenario }) {
        const images = scenario.images()
        const { widthPt, heightPt, columnGapPt, rowGapPt } = scenario.cell
        const bytes = (cell: CatalogCell): Uint8Array =>
            (cell.kind === 'photo' ? images.photos : images.icons)[
                cell.index
            ] ?? new Uint8Array()
        return jsx(Document, {
            title: 'Image catalog',
            children: scenario.pageRows.map((rows) =>
                jsx(Page, {
                    size: 'A4',
                    className: 'p-[40pt] text-[9pt]',
                    children: rows.map((row) =>
                        jsx(View, {
                            className: `mb-[${rowGapPt}pt] flex flex-row gap-[${columnGapPt}pt]`,
                            children: row.map((cell) =>
                                jsx(View, {
                                    className: `w-[${widthPt}pt]`,
                                    children: [
                                        jsx(Image, {
                                            src: bytes(cell),
                                            className: `h-[${heightPt}pt] w-[${widthPt}pt]`,
                                        }),
                                        jsx(Text, {
                                            className: 'mt-[2pt]',
                                            children: cell.caption,
                                        }),
                                    ],
                                }),
                            ),
                        }),
                    ),
                }),
            ),
        })
    }

// The S2 invoice, written as JSX (compiled to `jsx()` as above). Sizes and
// colors match the other adapters: 9 pt text with the font's own line
// height (`leading-[normal]`, as React-PDF and pdfmake), 42/57/64 pt margins, the
// item table with relative column widths, zebra rows and a rule below the
// header row, totals in a 200 pt block, the footer 28 pt above the paper
// edge. Cells print the shared, pre-formatted strings.
//
//     <Document title={view.title}>
//         <Page size="A4" className="pt-14 px-19 pb-[64pt] text-[9pt] leading-[normal]">
//             <View className="mb-[28pt] flex justify-between">
//                 <Image src={logo} style={{ width, height }} />
//                 <View className="text-right">{supplier lines}</View>
//             </View>
//             <Text className={senderClass}>{view.senderLine}</Text>
//             <View className="mb-[24pt] flex justify-between">…</View>
//             <Text className="mb-[12pt] text-[16pt] font-bold">{view.title}</Text>
//             <Table columns={columns} cellClassName="px-[3pt]">
//                 <Row header className={headerClass}>{header cells}</Row>
//                 {view.rows.map((row) => <Row className={rowClass}>{cells}</Row>)}
//             </Table>
//             <View className="mt-[10pt] ml-auto w-[200pt]">{totals}</View>
//             <View className={footerClass}><Text>{view.footerLine}</Text></View>
//         </Page>
//     </Document>
const muted = 'text-[7pt] text-[#6b7280]'
const headerClass = 'border-b border-[#111827] py-[4pt] font-bold'
const rowClass = 'py-[3pt] even:bg-[#f3f4f6]'
const footerClass = `absolute bottom-[28pt] left-[57pt] right-[57pt] ${muted}`

const invoiceComponent = (
    { Document, Page, View, Text, Image, Table, Row, Cell }: RentnerPdf,
    { jsx }: JsxRuntime,
    logo: { png: Uint8Array; widthPt: number; heightPt: number },
): Component<{ view: InvoiceView }> =>
    function Invoice({ view }) {
        const columns = view.columns.map((column) => ({
            width: `${column.weight}fr`,
            align: column.align,
        }))
        const cells = (values: readonly string[]): PdfElement[] =>
            view.columns.map((_, index) =>
                jsx(Cell, { children: values[index] ?? '' }),
            )
        return jsx(Document, {
            title: view.title,
            children: jsx(Page, {
                size: 'A4',
                className: 'pt-14 px-19 pb-[64pt] text-[9pt] leading-[normal]',
                children: [
                    jsx(View, {
                        className: 'mb-[28pt] flex justify-between',
                        children: [
                            jsx(Image, {
                                src: logo.png,
                                style: {
                                    width: logo.widthPt,
                                    height: logo.heightPt,
                                },
                            }),
                            jsx(View, {
                                className: 'text-right',
                                children: view.supplierLines.map(
                                    (line, index) =>
                                        jsx(Text, {
                                            className:
                                                index === 0 ? 'font-bold' : '',
                                            children: line,
                                        }),
                                ),
                            }),
                        ],
                    }),
                    jsx(Text, {
                        className: `mb-[6pt] ${muted}`,
                        children: view.senderLine,
                    }),
                    jsx(View, {
                        className: 'mb-[24pt] flex justify-between',
                        children: [
                            jsx(View, {
                                children: view.recipientLines.map((line) =>
                                    jsx(Text, { children: line }),
                                ),
                            }),
                            jsx(View, {
                                children: view.meta.map(([label, value]) =>
                                    jsx(View, {
                                        className: 'flex justify-end',
                                        children: [
                                            jsx(Text, {
                                                className:
                                                    'w-[80pt] text-[#6b7280]',
                                                children: label,
                                            }),
                                            jsx(Text, { children: value }),
                                        ],
                                    }),
                                ),
                            }),
                        ],
                    }),
                    jsx(Text, {
                        className: 'mb-[12pt] text-[16pt] font-bold',
                        children: view.title,
                    }),
                    jsx(Table, {
                        columns,
                        cellClassName: 'px-[3pt]',
                        children: [
                            jsx(Row, {
                                header: true,
                                className: headerClass,
                                children: cells(
                                    view.columns.map((column) => column.header),
                                ),
                            }),
                            ...view.rows.map((values) =>
                                jsx(Row, {
                                    className: rowClass,
                                    children: cells(values),
                                }),
                            ),
                        ],
                    }),
                    jsx(View, {
                        className: 'mt-[10pt] ml-auto w-[200pt]',
                        children: view.totals.map(([label, value], index) =>
                            jsx(View, {
                                className:
                                    index === view.totals.length - 1
                                        ? 'flex justify-between py-[2pt] font-bold'
                                        : 'flex justify-between py-[2pt]',
                                children: [
                                    jsx(Text, { children: label }),
                                    jsx(Text, { children: value }),
                                ],
                            }),
                        ),
                    }),
                    jsx(View, {
                        className: footerClass,
                        children: jsx(Text, { children: view.footerLine }),
                    }),
                ],
            }),
        })
    }

// S4 and S12, written as JSX (compiled to `jsx()` as above): a data-driven
// table, whose rows travel to the engine as columns of compact data. The
// amounts are integer cents written by the column's number format; the
// other libraries print the same strings, formatted before rendering.
//
//     <Document title="Journal">
//         <Page size="A4" className="pt-[42pt] px-[57pt] pb-[78pt] text-[8pt] leading-[normal]">
//             <Table
//                 data={scenario.rows}
//                 columns={columns}
//                 cellClassName="px-[3pt]"
//                 headerClassName="h-[14pt] font-bold bg-[#e5e7eb]"
//                 rowClassName="h-[14pt] odd:bg-[#f3f4f6]"
//                 runningTotals={scenario.runningTotals ? totals : undefined}
//             />
//         </Page>
//     </Document>
const ledgerKeys = [
    'date',
    'voucher',
    'text',
    'account',
    'amountCents',
] as const

const ledgerColumns = ledgerLayout.columns.map((column, index) => {
    const key = ledgerKeys[index] ?? 'text'
    const width = column.width === null ? '1fr' : `${column.width}pt`
    return key === 'amountCents'
        ? {
              key,
              header: column.header,
              width,
              align: column.align,
              sum: true,
              format: { minorUnits: 2, decimal: ',', group: '.', suffix: ' €' },
          }
        : { key, header: column.header, width, align: column.align }
})

const ledgerComponent = (
    { Document, Page, Table }: RentnerPdf,
    { jsx }: JsxRuntime,
): Component<{ scenario: TableScenario }> =>
    function Ledger({ scenario }) {
        const { margins, fontSize, rowHeight, cellPaddingX } = ledgerLayout
        return jsx(Document, {
            title: 'Journal',
            children: jsx(Page, {
                size: 'A4',
                className: `pt-[${margins.top}pt] px-[${margins.left}pt] pb-[${margins.bottom}pt] text-[${fontSize}pt] leading-[normal]`,
                children: jsx(Table, {
                    data: scenario.rows,
                    columns: ledgerColumns,
                    cellClassName: `px-[${cellPaddingX}pt]`,
                    headerClassName: `h-[${rowHeight}pt] font-bold bg-[${ledgerLayout.headerFill}]`,
                    rowClassName: `h-[${rowHeight}pt] odd:bg-[${ledgerLayout.zebraFill}]`,
                    ...(scenario.runningTotals
                        ? {
                              runningTotals: {
                                  carryForwardLabel:
                                      ledgerLayout.carryForwardLabel,
                                  broughtForwardLabel:
                                      ledgerLayout.broughtForwardLabel,
                                  className: `h-[${rowHeight}pt] font-bold`,
                              },
                          }
                        : {}),
                }),
            }),
        })
    }

export const rentnerPdfAdapter: Adapter = {
    setup: async (assets) => {
        const { pdf, runtime } = await load()
        // Same inputs as the other libraries: only the Roboto files, without
        // the bundled Noto Sans fallback family.
        const engine = await pdf.createEngine({
            fonts: [assets.fonts.regular.bytes, assets.fonts.bold.bytes],
            defaultFont: false,
        })
        const Hello = helloComponent(pdf, runtime)
        const Report = reportComponent(pdf, runtime)
        const Catalog = catalogComponent(pdf, runtime)
        const Invoice = invoiceComponent(pdf, runtime, assets.logo)
        const Ledger = ledgerComponent(pdf, runtime)
        const element = (scenario: Scenario): PdfElement => {
            switch (scenario.kind) {
                case 'hello':
                    return runtime.jsx(Hello, { text: scenario.text })
                case 'report':
                    return runtime.jsx(Report, { report: scenario.report })
                case 'images':
                    return runtime.jsx(Catalog, { scenario })
                case 'invoice':
                    return runtime.jsx(Invoice, { view: scenario.view })
                case 'table':
                    return runtime.jsx(Ledger, { scenario })
            }
        }
        return {
            render: async (scenario) => engine.render(element(scenario)),
        }
    },
}
