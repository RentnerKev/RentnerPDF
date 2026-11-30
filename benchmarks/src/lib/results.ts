import type { BenchmarkResults, WarmResult } from '../measure/Types/result.ts'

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
