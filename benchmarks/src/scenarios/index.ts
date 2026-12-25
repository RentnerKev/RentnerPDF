import { chartsScenario } from './charts.ts'
import { helloScenario } from './hello.ts'
import { imagesScenario } from './images.ts'
import { invoiceScenario } from './invoice.ts'
import { largeReportScenario } from './large-report.ts'
import { isLoadScenarioId } from './load.ts'
import { reportScenario } from './report.ts'
import { statementScenario, tableScenario } from './table.ts'
import { typographyScenario } from './typography.ts'
import type {
    DocumentScenarioId,
    Scenario,
    ScenarioId,
} from './Types/scenario.types.ts'

/** The document scenarios; the load scenarios live in `load.ts`. */
export const scenarios: Record<DocumentScenarioId, Scenario> = {
    s1: helloScenario,
    s2: invoiceScenario,
    s3: reportScenario,
    s4: tableScenario,
    s5: imagesScenario,
    s6: typographyScenario,
    s7: chartsScenario,
    s11: largeReportScenario,
    s12: statementScenario,
}

export const documentScenarioIds: readonly DocumentScenarioId[] = [
    's1',
    's2',
    's3',
    's4',
    's5',
    's6',
    's7',
    's11',
    's12',
]

/** Every scenario in the report's order. */
export const scenarioIds: readonly ScenarioId[] = [
    's1',
    's2',
    's3',
    's4',
    's5',
    's6',
    's7',
    's8',
    's9',
    's11',
    's12',
    's13',
]

export function isDocumentScenarioId(
    value: string,
): value is DocumentScenarioId {
    return Object.hasOwn(scenarios, value)
}

export function isScenarioId(value: string): value is ScenarioId {
    return isDocumentScenarioId(value) || isLoadScenarioId(value)
}
