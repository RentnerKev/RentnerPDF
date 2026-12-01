import type { InvoiceView } from './invoice-view.ts'
import type { ReportData } from './report.ts'

export type ScenarioId = 's1' | 's2' | 's3'

export interface Party {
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
    readonly id: ScenarioId
    readonly title: string
    readonly pages: number
    /** Strings that must appear in the extracted text (whitespace is ignored). */
    readonly expectedText: readonly string[]
    /** Every printed string; missing ones are reported, not failed (text fidelity). */
    readonly allText: readonly string[]
    /** How the scenario differs from its definition in 06 – Performance, for the report. */
    readonly note?: string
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
}

export interface ReportScenario extends ScenarioBase {
    readonly kind: 'report'
    readonly report: ReportData
}

export type Scenario = HelloScenario | InvoiceScenario | ReportScenario
