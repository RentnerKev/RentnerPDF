import type {
    BenchmarkResults,
    ConcurrencyPoint,
    LatencySummary,
    MassPoint,
    ServerMeasurement,
    WarmResult,
} from '../measure/Types/result.ts'

const isRecord = (value: unknown): value is Record<string, unknown> =>
    typeof value === 'object' && value !== null && !Array.isArray(value)

const isNumber = (value: unknown): value is number => typeof value === 'number'

/** The child prints `RESULT <json>` as its last line; library output may precede it. */
export const resultLine = (stdout: string): unknown => {
    const line = stdout
        .split(/\r?\n/)
        .findLast((entry) => entry.startsWith('RESULT '))
    if (line === undefined) throw new Error('child printed no RESULT line')
    return JSON.parse(line.slice('RESULT '.length))
}

export const isWarmResult = (value: unknown): value is WarmResult =>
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

export const isBenchmarkResults = (value: unknown): value is BenchmarkResults =>
    isRecord(value) &&
    isRecord(value.environment) &&
    typeof value.environment.date === 'string' &&
    Array.isArray(value.libraries) &&
    Array.isArray(value.records)

const isLatency = (value: unknown): value is LatencySummary =>
    isRecord(value) &&
    isNumber(value.samples) &&
    isNumber(value.p50Ms) &&
    isNumber(value.p99Ms) &&
    isNumber(value.maxMs)

export const isMassPoint = (value: unknown): value is MassPoint =>
    isRecord(value) &&
    isNumber(value.workers) &&
    (value.parallelism === 'workers' || value.parallelism === 'async') &&
    isNumber(value.documents) &&
    isNumber(value.docsPerSecond) &&
    isNumber(value.cpuMsPerDocument) &&
    isNumber(value.maxRssBytes)

export const isConcurrencyPoint = (value: unknown): value is ConcurrencyPoint =>
    isRecord(value) &&
    isNumber(value.concurrency) &&
    isNumber(value.documents) &&
    isNumber(value.docsPerSecond) &&
    isLatency(value.latency) &&
    isNumber(value.maxRssBytes)

export const isServerMeasurement = (
    value: unknown,
): value is ServerMeasurement =>
    isRecord(value) &&
    (value.server === 'node:http' || value.server === 'Bun.serve') &&
    isLatency(value.drift) &&
    (value.eventLoopDelay === undefined || isLatency(value.eventLoopDelay)) &&
    isNumber(value.cpuMs) &&
    isNumber(value.maxRssBytes)
