import { readFile } from 'node:fs/promises'
import { gzipSync } from 'node:zlib'
import { isLibraryId } from '../adapters/index.ts'
import type { LibraryId } from '../adapters/Types/adapter.types.ts'
import { localBuild, missingBuildMessage } from '../lib/local-build.ts'
import { isRecord } from '../lib/record.ts'
import { referenceMassPoint } from '../lib/results.ts'
import type {
    BenchmarkResults,
    RunRecord,
    Runtime,
} from '../measure/Types/result.types.ts'
import { isScenarioId } from '../scenarios/index.ts'
import type { ScenarioId } from '../scenarios/Types/scenario.types.ts'
import type {
    BinaryMetric,
    Budget,
    BudgetFile,
    BudgetMetric,
    BudgetPlatform,
    PlatformLimit,
    RecordField,
    RecordMetric,
} from './Types/budget.types.ts'
import { needsFirstLimit } from './evaluate.ts'

function isNumber(value: unknown): value is number {
    return typeof value === 'number' && Number.isFinite(value)
}

const fields: ReadonlySet<string> = new Set<RecordField>([
    'warm-median',
    'peak-rss',
    'render-heap',
    'drift-p99',
    'event-loop-p99',
    'batch-wall',
    'batch-peak-rss',
    'batch-e-invoice-wall',
])

function isRecordMetric(value: unknown): value is RecordMetric {
    return (
        isRecord(value) &&
        value.kind === 'record' &&
        typeof value.library === 'string' &&
        isLibraryId(value.library) &&
        typeof value.scenario === 'string' &&
        isScenarioId(value.scenario) &&
        (value.runtime === 'bun' || value.runtime === 'node') &&
        typeof value.field === 'string' &&
        fields.has(value.field) &&
        (!value.field.startsWith('batch-') || value.scenario === 's8')
    )
}

function isMetric(value: unknown): value is BudgetMetric {
    if (!isRecord(value)) return false
    if (value.kind === 'binary-size') {
        return ['native', 'wasm', 'wasm-gzip'].includes(value.binary as string)
    }
    if (value.kind === 'ratio') {
        return (
            isRecordMetric(value.numerator) && isRecordMetric(value.denominator)
        )
    }
    return isRecordMetric(value)
}

function isLimit(value: unknown): value is PlatformLimit {
    return (
        isRecord(value) &&
        (value.max === undefined || isNumber(value.max)) &&
        (value.baseline === undefined || isNumber(value.baseline)) &&
        (value.tolerance === undefined ||
            (isNumber(value.tolerance) && value.tolerance >= 0)) &&
        // A baseline needs a tolerance, and a budget needs one kind of limit.
        (value.baseline === undefined) === (value.tolerance === undefined) &&
        (value.baseline !== undefined || value.max !== undefined)
    )
}

/** The fields of a budget that the base-branch comparison reads. */
function hasBudgetLimits(value: unknown): value is Record<string, unknown> {
    return (
        isRecord(value) &&
        typeof value.id === 'string' &&
        /^[a-z0-9-]+$/.test(value.id) &&
        typeof value.description === 'string' &&
        ['bytes', 'ms', 'ratio'].includes(value.unit as string) &&
        (value.tier === undefined ||
            value.tier === 'pull-request' ||
            value.tier === 'full') &&
        isRecord(value.platforms) &&
        Object.entries(value.platforms).every(
            ([platform, limit]) =>
                (platform === 'linux' || platform === 'windows') &&
                isLimit(limit),
        )
    )
}

function isBudget(value: unknown): value is Budget {
    return (
        hasBudgetLimits(value) &&
        isMetric(value.metric) &&
        (value.aggregate === undefined ||
            value.aggregate === 'median' ||
            value.aggregate === 'min') &&
        typeof value.variance === 'string'
    )
}

function isUnique(ids: readonly unknown[]): boolean {
    return new Set(ids).size === ids.length
}

export function isBudgetFile(value: unknown): value is BudgetFile {
    return (
        isRecord(value) &&
        isNumber(value.repeats) &&
        value.repeats >= 1 &&
        Array.isArray(value.budgets) &&
        value.budgets.every(isBudget) &&
        isUnique(value.budgets.map((budget) => budget.id))
    )
}

export async function readBudgetFile(path: string): Promise<BudgetFile> {
    const parsed: unknown = JSON.parse(await readFile(path, 'utf8'))
    if (!isBudgetFile(parsed)) throw new Error(`invalid budget file: ${path}`)
    return parsed
}

/**
 * The base branch's budget file, or `undefined` when the base branch has no
 * budgets (`{}`): then every budget is new. Its budgets need only the fields
 * the comparison reads, so a budget whose scenario or library this branch
 * removed still counts as removed. Anything else throws: an unreadable base
 * must not hide loosened or removed budgets.
 */
export function parseBaseBudgetFile(
    value: unknown,
    path: string,
): BudgetFile | undefined {
    if (isRecord(value) && value.budgets === undefined) return undefined
    if (
        !isRecord(value) ||
        !Array.isArray(value.budgets) ||
        !value.budgets.every(hasBudgetLimits) ||
        !isUnique(value.budgets.map((budget) => budget.id))
    ) {
        throw new Error(`invalid base budget file: ${path}`)
    }
    return value as unknown as BudgetFile
}

/** The budget platform of this machine, or `undefined` for others. */
export function currentPlatform(
    platform: NodeJS.Platform = process.platform,
): BudgetPlatform | undefined {
    if (platform === 'linux') return 'linux'
    if (platform === 'win32') return 'windows'
    return undefined
}

/** Whether a run on `platform` measures the budget (see `Budget.platforms`). */
export function isMeasured(
    { platforms }: Pick<Budget, 'platforms'>,
    platform: BudgetPlatform,
): boolean {
    return platforms[platform] !== undefined || needsFirstLimit({ platforms })
}

/** One harness invocation: a scenario and runtime with the libraries it needs. */
interface HarnessRun {
    readonly scenario: ScenarioId
    readonly runtime: Runtime
    readonly libraries: readonly LibraryId[]
}

function recordMetrics(metric: BudgetMetric): RecordMetric[] {
    if (metric.kind === 'record') return [metric]
    if (metric.kind === 'ratio') return [metric.numerator, metric.denominator]
    return []
}

/** The harness runs the record and ratio budgets need, in a stable order. */
export function harnessRuns(budgets: readonly Budget[]): HarnessRun[] {
    const runs = new Map<
        string,
        { run: HarnessRun; libraries: Set<LibraryId> }
    >()
    for (const metric of budgets.flatMap((budget) =>
        recordMetrics(budget.metric),
    )) {
        const key = `${metric.scenario} ${metric.runtime}`
        const entry = runs.get(key) ?? {
            run: {
                scenario: metric.scenario,
                runtime: metric.runtime,
                libraries: [],
            },
            libraries: new Set<LibraryId>(),
        }
        entry.libraries.add(metric.library)
        runs.set(key, entry)
    }
    return [...runs.values()].map(({ run, libraries }) => ({
        scenario: run.scenario,
        runtime: run.runtime,
        libraries: [...libraries].toSorted(),
    }))
}

function fieldValue(record: RunRecord, field: RecordField): number | undefined {
    switch (field) {
        case 'warm-median':
            return record.warm?.warm.medianMs
        case 'peak-rss':
            return record.warm?.memory.maxRssBytes ?? record.server?.maxRssBytes
        case 'render-heap':
            return record.warm?.memory.renderHeapBytes
        case 'drift-p99':
            return record.server?.drift.p99Ms
        case 'event-loop-p99':
            return record.server?.eventLoopDelay?.p99Ms
        case 'batch-wall':
            return referenceMassPoint(record)?.wallMs
        case 'batch-peak-rss':
            return referenceMassPoint(record)?.maxRssBytes
        case 'batch-e-invoice-wall':
            return referenceMassPoint(record, true)?.wallMs
    }
}

/** A record value from harness results; failed or ungated records count as missing. */
function recordValue(
    results: readonly BenchmarkResults[],
    metric: RecordMetric,
): number | undefined {
    for (const result of results) {
        const record = result.records.find(
            (entry) =>
                entry.library === metric.library &&
                entry.scenario === metric.scenario &&
                entry.runtime === metric.runtime,
        )
        if (record === undefined) continue
        if (record.error || !record.gate?.passed) return undefined
        const value = fieldValue(record, metric.field)
        return isNumber(value) ? value : undefined
    }
    return undefined
}

/** The value of a record or ratio budget in one repeat of the harness runs. */
export function metricValue(
    results: readonly BenchmarkResults[],
    metric: BudgetMetric,
): number | undefined {
    if (metric.kind === 'record') return recordValue(results, metric)
    if (metric.kind === 'ratio') {
        for (const result of results) {
            const numerator = recordValue([result], metric.numerator)
            const denominator = recordValue([result], metric.denominator)
            if (
                numerator !== undefined &&
                denominator !== undefined &&
                denominator > 0
            ) {
                return numerator / denominator
            }
        }
    }
    return undefined
}

/** Sizes of the local build; deterministic for a commit and platform. */
export async function binarySize(metric: BinaryMetric): Promise<number> {
    const build = localBuild()
    if (build === undefined) throw new Error(missingBuildMessage)
    if (metric.binary === 'native') return (await readFile(build.native)).length
    if (build.wasm === undefined) {
        throw new Error(
            'the WebAssembly engine is not built (bun run build:wasm)',
        )
    }
    const module = await readFile(build.wasm.module)
    return metric.binary === 'wasm'
        ? module.length
        : gzipSync(module, { level: 9 }).length
}
