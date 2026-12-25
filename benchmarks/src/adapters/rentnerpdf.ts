import { pathToFileURL } from 'node:url'
import type {
    CellProps,
    DataTableProps,
    DocumentProps,
    ImageProps,
    PageNumberProps,
    PageProps,
    RowProps,
    SvgProps,
    TableProps,
    TextProps,
    TotalPagesProps,
    ViewProps,
} from '../../../web/src/components/Types/props.types.ts'
import type {
    BatchOptions,
    BatchRendered,
} from '../../../web/src/engine/Types/render-options.types.ts'
import type {
    Invoice,
    InvoiceInput,
} from '../../../web/src/invoice/Types/invoice.types.ts'
import type { EInvoiceOptions } from '../../../web/src/invoice/Types/presentation.types.ts'
import type {
    Component,
    PdfElement,
    PdfNode,
} from '../../../web/src/jsx/Types/element.types.ts'
import { eInvoiceInput } from '../lib/e-invoice.ts'
import {
    localBuild,
    missingBuildMessage,
    missingWasmBuildMessage,
} from '../lib/local-build.ts'
import { chartLayout, chartSvg } from '../scenarios/charts.ts'
import type { InvoiceView } from '../scenarios/Types/invoice-view.types.ts'
import type { ReportData } from '../scenarios/Types/report.types.ts'
import type {
    CatalogCell,
    ChartsScenario,
    ImagesScenario,
    InvoiceScenario,
    LedgerRow,
    Scenario,
    TableScenario,
    TypographyScenario,
} from '../scenarios/Types/scenario.types.ts'
import {
    type Build,
    invoiceDocument,
    ledgerDocument,
    type Logo,
} from './rentnerpdf-documents.ts'
import type { Adapter } from './Types/adapter.types.ts'

/** The engine backends the harness compares in S10. */
export type Backend = 'native' | 'wasm'

/** The part of the `@rentnerkev/pdf` API the harness uses. */
interface RentnerPdf {
    createEngine(options: {
        fonts: readonly Uint8Array[]
        defaultFont?: boolean
        backend?: Backend
    }): Promise<{
        render(element: PdfElement): Promise<Uint8Array>
        renderMany(
            elements: Iterable<PdfElement>,
            options: BatchOptions & { readonly stopOnError: true },
        ): AsyncIterable<BatchRendered>
    }>
    Document: Component<DocumentProps<PdfNode>>
    Page: Component<PageProps<PdfNode>>
    View: Component<ViewProps<PdfNode>>
    Text: Component<TextProps<PdfNode>>
    Image: Component<ImageProps>
    Svg: Component<SvgProps>
    Table: Component<TableProps<PdfNode> | DataTableProps<LedgerRow>>
    Row: Component<RowProps<PdfNode>>
    Cell: Component<CellProps<PdfNode>>
    PageNumber: Component<PageNumberProps>
    TotalPages: Component<TotalPagesProps>
    createInvoice(input: InvoiceInput): Invoice
}

/** `@rentnerkev/pdf/jsx-runtime`: what the JSX transform compiles to. */
interface JsxRuntime {
    readonly jsx: <P extends object>(
        type: Component<P>,
        props: NoInfer<P>,
    ) => PdfElement
}

/** The WebAssembly glue's init function; repeated calls return the exports. */
interface WasmGlue {
    default(): Promise<{ readonly memory: { readonly buffer: ArrayBuffer } }>
}

async function load(backend: Backend): Promise<{
    pdf: RentnerPdf
    runtime: JsxRuntime
    glueUrl?: string
}> {
    const build = localBuild()
    if (!build) throw new Error(missingBuildMessage)
    // The documented development overrides of the native and WASM loaders.
    process.env.RENTNERPDF_NATIVE_LIBRARY_PATH ??= build.native
    let glueUrl: string | undefined
    if (backend === 'wasm') {
        if (build.wasm === undefined) throw new Error(missingWasmBuildMessage)
        process.env.RENTNERPDF_WASM_PATH ??= build.wasm.glue
        glueUrl = pathToFileURL(process.env.RENTNERPDF_WASM_PATH).href
    }
    const [pdf, runtime] = await Promise.all([
        import(pathToFileURL(build.entry).href),
        import(pathToFileURL(build.jsxRuntime).href),
    ])
    return {
        pdf: pdf as RentnerPdf,
        runtime: runtime as JsxRuntime,
        ...(glueUrl === undefined ? {} : { glueUrl }),
    }
}

/**
 * Reads the linear memory of the engine's WebAssembly instance: the loader
 * imported the glue from the same URL, so this import is the same module,
 * and its init function returns the existing exports.
 */
async function wasmMemory(glueUrl: string): Promise<() => number> {
    const glue = (await import(glueUrl)) as WasmGlue
    const { memory } = await glue.default()
    return () => memory.buffer.byteLength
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
function helloComponent(
    { Document, Page, Text }: RentnerPdf,
    { jsx }: JsxRuntime,
): Component<{ text: string }> {
    return function Hello({ text }) {
        return jsx(Document, {
            title: 'Hello world',
            children: jsx(Page, {
                size: 'A4',
                className: 'pt-14 px-19 pb-[64pt]',
                children: jsx(Text, { className: 'text-base', children: text }),
            }),
        })
    }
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

function reportComponent(
    { Document, Page, Text, PageNumber, TotalPages }: RentnerPdf,
    { jsx }: JsxRuntime,
): Component<{ report: ReportData }> {
    return function Report({ report }) {
        function paragraph(text: string): PdfElement {
            return jsx(Text, { className: 'mb-[6pt]', children: text })
        }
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
function catalogComponent(
    { Document, Page, Text, View, Image }: RentnerPdf,
    { jsx }: JsxRuntime,
): Component<{ scenario: ImagesScenario }> {
    return function Catalog({ scenario }) {
        const images = scenario.images()
        const { widthPt, heightPt, columnGapPt, rowGapPt } = scenario.cell
        function bytes(cell: CatalogCell): Uint8Array {
            return (
                (cell.kind === 'photo' ? images.photos : images.icons)[
                    cell.index
                ] ?? new Uint8Array()
            )
        }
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
}

function typographyComponent(
    { Document, Page, Text }: RentnerPdf,
    { jsx }: JsxRuntime,
): Component<{ scenario: TypographyScenario }> {
    return function Typography({ scenario }) {
        return jsx(Document, {
            title: scenario.title,
            lang: 'de-DE',
            children: jsx(Page, {
                size: 'A4',
                className: 'p-[40pt] text-base',
                children: [
                    jsx(Text, {
                        className: 'mb-4 text-2xl font-bold',
                        children: scenario.title,
                    }),
                    jsx(Text, {
                        className: 'mb-4 w-[110pt] hyphens-auto text-justify',
                        children: scenario.latin,
                    }),
                    jsx(Text, {
                        lang: 'ar',
                        dir: 'rtl',
                        children: scenario.arabic,
                    }),
                    jsx(Text, { lang: 'zh-CN', children: scenario.chinese }),
                    jsx(Text, { children: scenario.emoji }),
                ],
            }),
        })
    }
}

function chartsComponent(
    { Document, Page, View, Text, Svg }: RentnerPdf,
    { jsx }: JsxRuntime,
): Component<{ scenario: ChartsScenario }> {
    return function Charts({ scenario }) {
        const { width, height, margin, gap, captionHeight, fontSize } =
            chartLayout
        return jsx(Document, {
            title: scenario.title,
            children: scenario.pageRows.map((rows) =>
                jsx(Page, {
                    size: 'A4',
                    className: `p-[${margin}pt] text-[${fontSize}pt]`,
                    children: rows.map((row) =>
                        jsx(View, {
                            className: `mb-[${gap}pt] flex flex-row gap-[${gap}pt]`,
                            children: row.map((chart) =>
                                jsx(View, {
                                    children: [
                                        jsx(Svg, {
                                            src: chartSvg(chart),
                                            className: `h-[${height}pt] w-[${width}pt]`,
                                        }),
                                        jsx(Text, {
                                            className: `h-[${captionHeight}pt]`,
                                            children: chart.caption,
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
}

// The S2 invoice and the S4/S12 ledgers live in rentnerpdf-documents.ts,
// shared with the factory and React adapters of S14; here they are
// components whose `h` is the automatic runtime's `jsx()`. An S8 e-invoice
// is the same component with `eInvoice`:
//
//     <Invoice view={scenario.view} eInvoice={{ invoice, profile: 'EN 16931' }} />
function jsxBuild(pdf: RentnerPdf, { jsx }: JsxRuntime): Build<PdfElement> {
    return (name, props) => jsx(pdf[name] as Component<object>, props)
}

function invoiceComponent(
    h: Build<PdfElement>,
    logo: Logo,
): Component<{ view: InvoiceView; eInvoice?: EInvoiceOptions }> {
    return function Invoice({ view, eInvoice }) {
        return invoiceDocument(h, view, logo, eInvoice)
    }
}

function ledgerComponent(
    h: Build<PdfElement>,
): Component<{ scenario: TableScenario }> {
    return function Ledger({ scenario }) {
        return ledgerDocument(h, scenario)
    }
}

function rentnerPdfAdapterFor(backend: Backend): Adapter {
    return {
        setup: async (assets) => {
            const { pdf, runtime, glueUrl } = await load(backend)
            // Same Roboto files as the other libraries. S6 adds the fixture
            // script and emoji fonts, without the bundled Noto Sans family.
            const engine = await pdf.createEngine({
                fonts: [
                    assets.fonts.regular.bytes,
                    assets.fonts.bold.bytes,
                    ...(assets.typographyFonts ?? []),
                ],
                defaultFont: false,
                backend,
            })
            const memory =
                glueUrl === undefined ? undefined : await wasmMemory(glueUrl)
            const Hello = helloComponent(pdf, runtime)
            const Report = reportComponent(pdf, runtime)
            const Catalog = catalogComponent(pdf, runtime)
            const Typography = typographyComponent(pdf, runtime)
            const Charts = chartsComponent(pdf, runtime)
            const h = jsxBuild(pdf, runtime)
            const Invoice = invoiceComponent(h, assets.logo)
            const Ledger = ledgerComponent(h)
            // Building the invoice model is part of every e-invoice's render.
            function invoiceElement(scenario: InvoiceScenario): PdfElement {
                return runtime.jsx(Invoice, {
                    view: scenario.view,
                    ...(scenario.eInvoice === true
                        ? {
                              eInvoice: {
                                  invoice: pdf.createInvoice(
                                      eInvoiceInput(scenario.invoice),
                                  ),
                                  profile: 'EN 16931',
                              },
                          }
                        : {}),
                })
            }
            function element(scenario: Scenario): PdfElement {
                switch (scenario.kind) {
                    case 'hello':
                        return runtime.jsx(Hello, { text: scenario.text })
                    case 'report':
                        return runtime.jsx(Report, { report: scenario.report })
                    case 'images':
                        return runtime.jsx(Catalog, { scenario })
                    case 'typography':
                        return runtime.jsx(Typography, { scenario })
                    case 'charts':
                        return runtime.jsx(Charts, { scenario })
                    case 'invoice':
                        return invoiceElement(scenario)
                    case 'table':
                        return runtime.jsx(Ledger, { scenario })
                }
            }
            function* documents(
                scenarios: Iterable<Scenario>,
            ): Iterable<PdfElement> {
                for (const scenario of scenarios) yield element(scenario)
            }
            return {
                render: async (scenario) => engine.render(element(scenario)),
                renderBatch: (scenarios, concurrency) =>
                    engine.renderMany(documents(scenarios), {
                        concurrency,
                        stopOnError: true,
                    }),
                ...(memory === undefined ? {} : { wasmMemoryBytes: memory }),
            }
        },
    }
}

/** The documented path: JSX and `className` on the native engine. */
export const rentnerPdfAdapter: Adapter = rentnerPdfAdapterFor('native')

/** The same components on the WebAssembly engine (S10). */
export const rentnerPdfWasmAdapter: Adapter = rentnerPdfAdapterFor('wasm')
