import { libraries } from '../adapters/index.ts'
import type { LibraryId, Renderer } from '../adapters/Types/adapter.types.ts'
import { loadAssets } from '../lib/assets.ts'
import type { ScenarioId } from '../scenarios/Types/scenario.types.ts'

export function forceGc(): (() => void) | undefined {
    if (typeof Bun !== 'undefined') return () => Bun.gc(true)
    return globalThis.gc
}

/**
 * mitata options for the warm samples of a document scenario. `gc` alone
 * collects once, before the first sample; `inner_gc` also collects around
 * every sample, outside its time, so garbage from earlier renders is never
 * collected inside a later one. mitata doubles `min_cpu_time` for it.
 *
 * Above `samples_threshold` (12 by default) mitata drops the two fastest and
 * two slowest samples. The reported p95, minimum and maximum cover every
 * render, so no sample is dropped.
 */
export function samplingOptions(
    gc: (() => void) | undefined,
    quick: boolean,
    minSamples?: number,
) {
    return {
        gc: gc ?? false,
        inner_gc: gc !== undefined,
        min_cpu_time: quick ? 250e6 : 2e9,
        samples_threshold: Number.POSITIVE_INFINITY,
        ...(minSamples === undefined ? {} : { min_samples: minSamples }),
    }
}

/** `process.resourceUsage().maxRSS` in bytes: the peak of the whole process. */
export function maxRssBytes(): number {
    return typeof process.resourceUsage === 'function'
        ? process.resourceUsage().maxRSS * 1024
        : Number.NaN
}

/** User plus system CPU time of the whole process since `start`, in ms. */
export function cpuMsSince(start: NodeJS.CpuUsage): number {
    const delta = process.cpuUsage(start)
    return (delta.user + delta.system) / 1000
}

/** Loads only `library` and sets it up idiomatically (warm instance). */
export async function setupRenderer(
    library: LibraryId,
    scenario?: ScenarioId,
): Promise<{ renderer: Renderer; setupMs: number }> {
    const start = performance.now()
    const adapter = await libraries[library].load()
    const renderer = await adapter.setup(await loadAssets(scenario))
    return { renderer, setupMs: performance.now() - start }
}

/** Prints the child's result as its last stdout line. */
export function printResult(result: object): void {
    process.stdout.write(`RESULT ${JSON.stringify(result)}\n`)
}

/** Runs a child's main function; failures go to stderr and exit code 1. */
export async function runMain(main: () => Promise<void>): Promise<void> {
    try {
        await main()
    } catch (error) {
        process.stderr.write(
            `${error instanceof Error ? (error.stack ?? error.message) : String(error)}\n`,
        )
        process.exitCode = 1
    }
}
