import type { LatencySummary, TimeSummary } from '../measure/Types/result.ts'

/** Linear-interpolated percentile of an ascending array. */
export const percentile = (sorted: readonly number[], p: number): number => {
    if (sorted.length === 0) return Number.NaN
    const rank = (sorted.length - 1) * p
    const lower = Math.floor(rank)
    const upper = Math.ceil(rank)
    const low = sorted[lower] ?? Number.NaN
    const high = sorted[upper] ?? low
    return low + (high - low) * (rank - lower)
}

/** Summarizes durations given in milliseconds. */
export const summarize = (durationsMs: readonly number[]): TimeSummary => {
    const sorted = durationsMs.toSorted((a, b) => a - b)
    const n = sorted.length
    const mean = n === 0 ? Number.NaN : sorted.reduce((a, b) => a + b, 0) / n
    const variance =
        n < 2
            ? 0
            : sorted.reduce((sum, value) => sum + (value - mean) ** 2, 0) /
              (n - 1)
    return {
        samples: n,
        medianMs: percentile(sorted, 0.5),
        p95Ms: percentile(sorted, 0.95),
        meanMs: mean,
        minMs: sorted[0] ?? Number.NaN,
        maxMs: sorted.at(-1) ?? Number.NaN,
        ci95Ms: n < 2 ? 0 : (1.96 * Math.sqrt(variance)) / Math.sqrt(n),
    }
}

/** Tail percentiles of latencies given in milliseconds (load scenarios). */
export const latencySummary = (
    durationsMs: readonly number[],
): LatencySummary => {
    const sorted = durationsMs.toSorted((a, b) => a - b)
    const n = sorted.length
    return {
        samples: n,
        p50Ms: percentile(sorted, 0.5),
        p99Ms: percentile(sorted, 0.99),
        maxMs: sorted.at(-1) ?? Number.NaN,
        meanMs: n === 0 ? Number.NaN : sorted.reduce((a, b) => a + b, 0) / n,
    }
}
