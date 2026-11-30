import { constants, setPriority } from 'node:os'

import type { RuntimeId, Timing } from './Types/bench.types.ts'

interface BunGlobal {
    Bun?: { gc(force: boolean): void }
    gc?: () => void
}

export const runtime: RuntimeId =
    'Bun' in globalThis && (globalThis as BunGlobal).Bun ? 'bun' : 'node'

/**
 * Raises the benchmark process above other normal-priority work on a shared
 * machine; failures (missing rights) are ignored.
 */
export function raisePriority(): void {
    try {
        setPriority(constants.priority.PRIORITY_ABOVE_NORMAL)
    } catch {
        // Measurements still run at normal priority.
    }
}

/** Full GC; Node needs `--expose-gc`. */
export function collectGarbage(): void {
    const scope = globalThis as BunGlobal
    if (scope.Bun) scope.Bun.gc(true)
    else if (scope.gc) scope.gc()
    else throw new Error('Run Node with --expose-gc')
}

export function argument(name: string): string {
    const index = process.argv.indexOf(`--${name}`)
    const value = index === -1 ? undefined : process.argv[index + 1]
    if (value === undefined) throw new Error(`Missing --${name}`)
    return value
}

function percentile(sorted: readonly number[], fraction: number): number {
    const index = Math.min(
        sorted.length - 1,
        Math.ceil(fraction * sorted.length) - 1,
    )
    return sorted[Math.max(0, index)]!
}

/** Median and p95 (nearest rank) from raw samples. */
export function summarize(samples: readonly number[]): Timing {
    const sorted = samples.toSorted((a, b) => a - b)
    return {
        samples: sorted.length,
        median: percentile(sorted, 0.5),
        p95: percentile(sorted, 0.95),
        min: sorted[0]!,
        max: sorted[sorted.length - 1]!,
    }
}
