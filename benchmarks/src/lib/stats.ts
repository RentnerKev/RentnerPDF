import type {
    LatencySummary,
    TimeSummary,
} from '../measure/Types/result.types.ts'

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

/** The 97.5 % quantile of Student's t for 1 to 30 degrees of freedom. */
const t975 = [
    12.7062, 4.3027, 3.1824, 2.7764, 2.5706, 2.4469, 2.3646, 2.306, 2.2622,
    2.2281, 2.201, 2.1788, 2.1604, 2.1448, 2.1314, 2.1199, 2.1098, 2.1009,
    2.093, 2.086, 2.0796, 2.0739, 2.0687, 2.0639, 2.0595, 2.0555, 2.0518,
    2.0484, 2.0452, 2.0423,
]

/**
 * The 97.5 % quantile of Student's t with `df` degrees of freedom, for the
 * 95 % confidence interval of a mean whose variance comes from the sample.
 * Above the table, the Cornish-Fisher expansion around the normal quantile
 * is accurate to 1e-4.
 */
export const tQuantile975 = (df: number): number => {
    const tabled = t975[df - 1]
    if (tabled !== undefined) return tabled
    const z = 1.959964
    return (
        z +
        (z ** 3 + z) / (4 * df) +
        (5 * z ** 5 + 16 * z ** 3 + 3 * z) / (96 * df ** 2) +
        (3 * z ** 7 + 19 * z ** 5 + 17 * z ** 3 - 15 * z) / (384 * df ** 3)
    )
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
        ci95Ms:
            n < 2
                ? 0
                : (tQuantile975(n - 1) * Math.sqrt(variance)) / Math.sqrt(n),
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
