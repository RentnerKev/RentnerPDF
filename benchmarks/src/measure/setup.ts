import { libraries } from '../adapters/index.ts'
import type { LibraryId, Renderer } from '../adapters/Types/adapter.ts'
import { loadAssets } from '../lib/assets.ts'
import type { ScenarioId } from '../scenarios/Types/scenario.ts'

export const forceGc = (): (() => void) | undefined => {
    if (typeof Bun !== 'undefined') return () => Bun.gc(true)
    return globalThis.gc
}

/** `process.resourceUsage().maxRSS` in bytes: the peak of the whole process. */
export const maxRssBytes = (): number =>
    typeof process.resourceUsage === 'function'
        ? process.resourceUsage().maxRSS * 1024
        : Number.NaN

/** User plus system CPU time of the whole process since `start`, in ms. */
export const cpuMsSince = (start: NodeJS.CpuUsage): number => {
    const delta = process.cpuUsage(start)
    return (delta.user + delta.system) / 1000
}

/** Loads only `library` and sets it up idiomatically (warm instance). */
export const setupRenderer = async (
    library: LibraryId,
    scenario?: ScenarioId,
): Promise<{ renderer: Renderer; setupMs: number }> => {
    const start = performance.now()
    const adapter = await libraries[library].load()
    const renderer = await adapter.setup(await loadAssets(scenario))
    return { renderer, setupMs: performance.now() - start }
}

/** Prints the child's result as its last stdout line. */
export const printResult = (result: object): void => {
    process.stdout.write(`RESULT ${JSON.stringify(result)}\n`)
}

/** Runs a child's main function; failures go to stderr and exit code 1. */
export const runMain = async (main: () => Promise<void>): Promise<void> => {
    try {
        await main()
    } catch (error) {
        process.stderr.write(
            `${error instanceof Error ? (error.stack ?? error.message) : String(error)}\n`,
        )
        process.exitCode = 1
    }
}
