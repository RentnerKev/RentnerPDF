/** Timing statistics in milliseconds. */
export interface Summary {
    readonly median: number
    readonly p95: number
    readonly min: number
    readonly mean: number
}

export function summarize(values: readonly number[]): Summary {
    const sorted = values.toSorted((a, b) => a - b)
    const rank = (quantile: number) =>
        sorted[Math.max(0, Math.ceil(quantile * sorted.length) - 1)] ??
        Number.NaN
    const mean = sorted.reduce((sum, value) => sum + value, 0) / sorted.length
    return {
        median: rank(0.5),
        p95: rank(0.95),
        min: sorted[0] ?? Number.NaN,
        mean,
    }
}

/** Full GC: `Bun.gc(true)` in Bun, `gc()` in Node (requires `--expose-gc`). */
export function collectGarbage(): void {
    if (typeof Bun !== 'undefined') {
        Bun.gc(true)
        return
    }
    const gc = (globalThis as { gc?: () => void }).gc
    if (!gc) throw new Error('Run Node with --expose-gc for heap measurements')
    gc()
}

/** Tracks the highest heap use seen at checkpoints and timer ticks. */
export interface HeapProbe {
    readonly sample: () => void
    readonly peakUsed: () => number
    readonly peakTotal: () => number
}

export function heapProbe(): HeapProbe {
    let peakUsed = 0
    let peakTotal = 0
    return {
        sample() {
            const { heapUsed, heapTotal } = process.memoryUsage()
            if (heapUsed > peakUsed) peakUsed = heapUsed
            if (heapTotal > peakTotal) peakTotal = heapTotal
        },
        peakUsed: () => peakUsed,
        peakTotal: () => peakTotal,
    }
}
