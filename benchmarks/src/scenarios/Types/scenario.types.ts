import type { CatalogImages } from '../../lib/catalog.ts'
import type { InvoiceView } from './invoice-view.types.ts'
import type { LoadScenarioId } from './load.types.ts'
import type { ReportData } from './report.types.ts'

/** Scenarios that render one document, measured by `measure/child.ts`. */
export type DocumentScenarioId =
    's1' | 's2' | 's3' | 's4' | 's5' | 's6' | 's7' | 's11' | 's12'

/** Every scenario: the documents and the load scenarios S8, S9 and S13. */
export type ScenarioId = DocumentScenarioId | LoadScenarioId

interface Party {
    readonly name: string
    readonly street: string
    readonly city: string
    readonly country: string
}

export interface InvoiceItem {
    readonly position: number
    readonly description: string
    readonly quantity: number
    readonly unitPriceCents: number
}

export interface InvoiceData {
    readonly number: string
    readonly date: string
    readonly customerNumber: string
    readonly supplier: Party & { readonly bankLine: string }
    readonly customer: Party
    readonly items: readonly InvoiceItem[]
    readonly vatRatePercent: number
}

interface ScenarioBase {
    readonly id: DocumentScenarioId
    readonly title: string
    readonly pages: number
    /** Strings that must appear in the extracted text (whitespace is ignored). */
    readonly expectedText: readonly string[]
    /** Every printed string; missing ones are reported, not failed (text fidelity). */
    readonly allText: readonly string[]
    /**
     * `allText` is in document order, so the text-fidelity check searches
     * it with a moving cursor: linear in the text, for very large documents.
     */
    readonly textInOrder?: boolean
    /** How the scenario differs from its definition in 06 – Performance, for the report. */
    readonly note?: string
    /** Image XObjects the PDF must contain at least (correctness gate). */
    readonly minImages?: number
    /** Vector paths the correctness gate must find in the PDF (S7). */
    readonly minPaths?: number
    /**
     * Loads inputs that are too costly to build at import time; the
     * orchestrator and every child await it before anything is measured.
     */
    readonly prepare?: () => Promise<void>
    /**
     * Large documents, so slow libraries finish: warm samples at least
     * (default 12), documents in the throughput batch (default 200; 0
     * derives throughput from the warm median) and cold-start runs at most. `--quick` renders them once per library,
     * without warm samples, batch or cold starts.
     */
    readonly sampling?: {
        readonly minSamples: number
        readonly batch: number
        readonly coldRuns: number
    }
    /**
     * How long one library's process may run (default: two hours for
     * scenarios with `sampling`, one hour otherwise); a library that runs
     * longer is stopped and reported as "did not finish".
     */
    readonly timeLimitMs?: number
}

export interface HelloScenario extends ScenarioBase {
    readonly kind: 'hello'
    readonly text: string
}

export interface InvoiceScenario extends ScenarioBase {
    readonly kind: 'invoice'
    readonly invoice: InvoiceData
    /** Pre-formatted strings, built once outside the measured render. */
    readonly view: InvoiceView
    /**
     * Embeds the invoice as Factur-X XML (profile EN 16931): the S8
     * e-invoice batches, rendered only by libraries with `eInvoice`.
     */
    readonly eInvoice?: boolean
}

export interface ReportScenario extends ScenarioBase {
    readonly kind: 'report'
    readonly report: ReportData
}

/** One catalog cell of S5: an image with its caption. */
export interface CatalogCell {
    readonly kind: 'photo' | 'icon'
    /** Index into `CatalogImages.photos` or `.icons`. */
    readonly index: number
    readonly caption: string
}

export interface ImagesScenario extends ScenarioBase {
    readonly kind: 'images'
    /** Cells per page, in rows. */
    readonly pageRows: readonly (readonly (readonly CatalogCell[])[])[]
    /** Image size and spacing in points; the caption is 9 pt below the image. */
    readonly cell: {
        readonly widthPt: number
        readonly heightPt: number
        readonly columnGapPt: number
        readonly rowGapPt: number
    }
    /** The image bytes, after `prepare()`; the same buffers for every render. */
    readonly images: () => CatalogImages
}

export interface TypographyScenario extends ScenarioBase {
    readonly kind: 'typography'
    readonly latin: string
    readonly arabic: string
    readonly chinese: string
    readonly emoji: string
}

interface ChartTrace {
    readonly d: string
    readonly stroke: string
    readonly strokeWidth: number
}

export interface Chart {
    readonly caption: string
    readonly traces: readonly ChartTrace[]
}

export interface ChartsScenario extends ScenarioBase {
    readonly kind: 'charts'
    readonly pageRows: readonly (readonly (readonly Chart[])[])[]
}

/** One booking of the table scenarios; `amount` is `amountCents` printed. */
export interface LedgerRow {
    readonly date: string
    readonly voucher: string
    readonly text: string
    readonly account: string
    readonly amountCents: number
    readonly amount: string
}

export interface TableScenario extends ScenarioBase {
    readonly kind: 'table'
    readonly rows: readonly LedgerRow[]
    /** Carried-forward and brought-forward rows at every page break (S12). */
    readonly runningTotals: boolean
}

export type Scenario =
    | HelloScenario
    | InvoiceScenario
    | ReportScenario
    | ImagesScenario
    | TypographyScenario
    | ChartsScenario
    | TableScenario
