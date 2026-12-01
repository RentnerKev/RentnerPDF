// S14, factories: the S2 invoice and the S4/S12 ledgers of the RentnerPDF
// adapter built with the factories (`document()`, `page()`, `view()`, …),
// the IR builders both JSX paths compile to. No elements, no evaluation:
// the measured path is IR objects, encoding and the engine.
import { pathToFileURL } from 'node:url'
import type {
    CellNodeInput,
    DocumentInput,
    NodeInput,
    PageInput,
    RowNodeInput,
} from '../../../web/src/ir/Types/input.ts'
import { localBuild, missingBuildMessage } from '../lib/local-build.ts'
import type { Scenario } from '../scenarios/Types/scenario.ts'
import {
    type Build,
    type Children,
    invoiceDocument,
    ledgerDocument,
} from './rentnerpdf-documents.ts'
import type { Adapter } from './Types/adapter.ts'

type Row = { t: 'row' } & RowNodeInput
type Cell = { t: 'cell' } & CellNodeInput

/** What a factory call returns. */
type FactoryNode = DocumentInput | PageInput | NodeInput | Row | Cell

/** The part of the `@rentnerkev/pdf` API this adapter uses. */
interface RentnerPdfFactories {
    createEngine(options: {
        fonts: readonly Uint8Array[]
        defaultFont?: boolean
    }): Promise<{ render(document: DocumentInput): Promise<Uint8Array> }>
    document(attributes: object, pages: readonly PageInput[]): DocumentInput
    page(attributes: object, children: readonly NodeInput[]): PageInput
    view(attributes: object, children: readonly NodeInput[]): NodeInput
    text(attributes: object, content: string): NodeInput
    image(attributes: object): NodeInput
    table(attributes: object, rows?: readonly Row[]): NodeInput
    row(attributes: object, cells: readonly Cell[]): Row
    cell(attributes: object, content: string): Cell
}

const load = async (): Promise<RentnerPdfFactories> => {
    const build = localBuild()
    if (!build) throw new Error(missingBuildMessage)
    process.env.RENTNERPDF_NATIVE_LIBRARY_PATH ??= build.native
    return (await import(
        pathToFileURL(build.entry).href
    )) as RentnerPdfFactories
}

const list = (children: Children<FactoryNode> | undefined): FactoryNode[] =>
    children === undefined
        ? []
        : Array.isArray(children)
          ? (children as FactoryNode[])
          : [children as FactoryNode]

/** `h` for the factories: one factory call per component. */
const factoryBuild =
    (pdf: RentnerPdfFactories): Build<FactoryNode> =>
    (name, { children, ...attributes }) => {
        switch (name) {
            case 'Document':
                return pdf.document(attributes, list(children) as PageInput[])
            case 'Page':
                return pdf.page(attributes, list(children) as NodeInput[])
            case 'View':
                return pdf.view(attributes, list(children) as NodeInput[])
            case 'Text':
                return pdf.text(attributes, String(children ?? ''))
            case 'Image':
                return pdf.image(attributes)
            case 'Table':
                return children === undefined
                    ? pdf.table(attributes)
                    : pdf.table(attributes, list(children) as Row[])
            case 'Row':
                return pdf.row(attributes, list(children) as Cell[])
            case 'Cell':
                return pdf.cell(attributes, String(children ?? ''))
        }
    }

export const rentnerPdfFactoriesAdapter: Adapter = {
    setup: async (assets) => {
        const pdf = await load()
        const engine = await pdf.createEngine({
            fonts: [assets.fonts.regular.bytes, assets.fonts.bold.bytes],
            defaultFont: false,
        })
        const h = factoryBuild(pdf)
        const build = (scenario: Scenario): DocumentInput => {
            switch (scenario.kind) {
                case 'invoice':
                    return invoiceDocument(
                        h,
                        scenario.view,
                        assets.logo,
                    ) as DocumentInput
                case 'table':
                    return ledgerDocument(h, scenario) as DocumentInput
                default:
                    throw new Error(
                        `S14 authoring paths cover S2, S4 and S12, not ${scenario.id}`,
                    )
            }
        }
        return { render: async (scenario) => engine.render(build(scenario)) }
    },
}
