import { readFile } from 'node:fs/promises'
import { referenceMassRun } from '../scenarios/load.ts'
import { isRecord } from './record.ts'
import type {
    BenchmarkResults,
    ConcurrencyPoint,
    LatencySummary,
    MassPoint,
    RunRecord,
    ServerMeasurement,
    WarmResult,
} from '../measure/Types/result.types.ts'

function isNumber(value: unknown): value is number {
    return typeof value === 'number'
}

/** The child prints `RESULT <json>` as its last line; library output may precede it. */
export function resultLine(stdout: string): unknown {
    const line = stdout
        .split(/\r?\n/)
        .findLast((entry) => entry.startsWith('RESULT '))
    if (line === undefined) throw new Error('child printed no RESULT line')
    return JSON.parse(line.slice('RESULT '.length))
}

/**
 * `resultLine` of a child that exited with code 0, or why it has none.
 * Library code can end the child early (`process.exit(0)`); that is the
 * library's failure, not the end of the whole run.
 */
export function childResult(
    stdout: string,
): { readonly value: unknown } | { readonly error: string } {
    try {
        return { value: resultLine(stdout) }
    } catch (error) {
        return { error: error instanceof Error ? error.message : String(error) }
    }
}

export function isWarmResult(value: unknown): value is WarmResult {
    return (
        isRecord(value) &&
        isNumber(value.setupMs) &&
        isNumber(value.firstRenderMs) &&
        isNumber(value.outputBytes) &&
        isRecord(value.warm) &&
        isNumber(value.warm.medianMs) &&
        isRecord(value.throughput) &&
        isNumber(value.throughput.docsPerSecond) &&
        isRecord(value.memory) &&
        isNumber(value.memory.maxRssBytes)
    )
}

export function isBenchmarkResults(value: unknown): value is BenchmarkResults {
    return (
        isRecord(value) &&
        isRecord(value.environment) &&
        typeof value.environment.date === 'string' &&
        Array.isArray(value.libraries) &&
        Array.isArray(value.records)
    )
}

/** A results file of a harness run; fails on anything else. */
export async function readBenchmarkResults(
    file: string,
): Promise<BenchmarkResults> {
    const parsed: unknown = JSON.parse(await readFile(file, 'utf8'))
    if (!isBenchmarkResults(parsed)) {
        throw new Error(`not a results file: ${file}`)
    }
    return parsed
}

function isLatency(value: unknown): value is LatencySummary {
    return (
        isRecord(value) &&
        isNumber(value.samples) &&
        isNumber(value.p50Ms) &&
        isNumber(value.p99Ms) &&
        isNumber(value.maxMs)
    )
}

export function isMassPoint(value: unknown): value is MassPoint {
    return (
        isRecord(value) &&
        isNumber(value.workers) &&
        (value.parallelism === 'workers' ||
            value.parallelism === 'async' ||
            value.parallelism === 'render-many') &&
        isNumber(value.documents) &&
        isNumber(value.wallMs) &&
        isNumber(value.docsPerSecond) &&
        isNumber(value.cpuMsPerDocument) &&
        isNumber(value.maxRssBytes) &&
        (value.eInvoice === undefined || typeof value.eInvoice === 'boolean')
    )
}

/**
 * The batch of the fixed size (budgets, fixed batch comparison): of plain
 * invoices, or of e-invoices.
 */
export function referenceMassPoint(
    record: RunRecord,
    eInvoices = false,
): MassPoint | undefined {
    return record.mass?.find(
        ({ documents, workers, eInvoice }) =>
            documents === referenceMassRun.documents &&
            workers === referenceMassRun.workers &&
            (eInvoice === true) === eInvoices,
    )
}

export function isConcurrencyPoint(value: unknown): value is ConcurrencyPoint {
    return (
        isRecord(value) &&
        isNumber(value.concurrency) &&
        isNumber(value.documents) &&
        isNumber(value.docsPerSecond) &&
        isLatency(value.latency) &&
        isNumber(value.maxRssBytes)
    )
}

export function isServerMeasurement(
    value: unknown,
): value is ServerMeasurement {
    return (
        isRecord(value) &&
        (value.server === 'node:http' || value.server === 'Bun.serve') &&
        isLatency(value.drift) &&
        (value.eventLoopDelay === undefined ||
            isLatency(value.eventLoopDelay)) &&
        isNumber(value.cpuMs) &&
        isNumber(value.maxRssBytes)
    )
}
