import { helloScenario } from './hello.ts'
import { invoiceScenario } from './invoice.ts'
import { reportScenario } from './report.ts'
import type { Scenario, ScenarioId } from './Types/scenario.ts'

export const scenarios: Record<ScenarioId, Scenario> = {
    s1: helloScenario,
    s2: invoiceScenario,
    s3: reportScenario,
}

export const scenarioIds: readonly ScenarioId[] = ['s1', 's2', 's3']

export const isScenarioId = (value: string): value is ScenarioId =>
    Object.hasOwn(scenarios, value)
