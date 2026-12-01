// Runs one library on one scenario in a fresh process and prints the result as
// the last stdout line (`RESULT <json>`). Started by run.ts, never imported.
import { writeFile } from 'node:fs/promises'
import { do_not_optimize, measure } from 'mitata'
import { libraries } from '../adapters/index.ts'
import type { Renderer } from '../adapters/Types/adapter.ts'
import { loadAssets } from '../lib/assets.ts'
import { parseChildArgs } from '../lib/child-args.ts'
import { summarize } from '../lib/stats.ts'
import { scenarios } from '../scenarios/index.ts'
import type { Scenario } from '../scenarios/Types/scenario.ts'
import type { MemoryPeaks, WarmResult } from './Types/result.ts'

const forceGc = (): (() => void) | undefined => {
    if (typeof Bun !== 'undefined') return () => Bun.gc(true)
    return globalThis.gc
}

const maxRssBytes = (): number =>
    typeof process.resourceUsage === 'function'
        ? process.resourceUsage().maxRSS * 1024
        : Number.NaN

const trackMemory = () => {
    let heapUsedBytes = 0
    let externalBytes = 0
    let arrayBuffersBytes = 0
    return {
        sample: () => {
            const usage = process.memoryUsage()
            heapUsedBytes = Math.max(heapUsedBytes, usage.heapUsed)
            externalBytes = Math.max(externalBytes, usage.external)
            arrayBuffersBytes = Math.max(arrayBuffersBytes, usage.arrayBuffers)
        },
        peaks: (): MemoryPeaks => ({
            maxRssBytes: maxRssBytes(),
            heapUsedBytes,
            externalBytes,
            arrayBuffersBytes,
        }),
    }
}

/**
 * The JS heap one render needs: after a full GC, the peak of `heapUsed`
 * sampled every millisecond (and when the render ends) above the heap
 * before it. Timers fire while a render awaits the engine or yields between
 * React's work chunks; synchronous stretches show up at their end.
 */
const probeHeap = async (
    renderer: Renderer,
    scenario: Scenario,
): Promise<number | undefined> => {
    const gc = forceGc()
    if (gc === undefined) return undefined
    gc()
    const baseline = process.memoryUsage().heapUsed
    let peak = baseline
    const sample = (): void => {
        peak = Math.max(peak, process.memoryUsage().heapUsed)
    }
    const timer = setInterval(sample, 1)
    try {
        do_not_optimize(await renderer.render(scenario))
    } finally {
        clearInterval(timer)
    }
    sample()
    return peak - baseline
}

const warmRun = async (
    renderer: Renderer,
    scenario: Scenario,
    setupMs: number,
    quick: boolean,
    out: string | undefined,
    heapProbe: boolean,
): Promise<WarmResult> => {
    const memory = trackMemory()
    const firstStart = performance.now()
    const first = await renderer.render(scenario)
    const firstRenderMs = performance.now() - firstStart
    memory.sample()
    if (out) await writeFile(out, first)
    const renderHeapBytes = heapProbe
        ? await probeHeap(renderer, scenario)
        : undefined
    const peaks = (): MemoryPeaks =>
        renderHeapBytes === undefined
            ? memory.peaks()
            : { ...memory.peaks(), renderHeapBytes }

    const gc = forceGc()
    const sampling = scenario.sampling
    if (quick && sampling !== undefined) {
        // A smoke test of a large document: the first render is the sample.
        return {
            setupMs,
            firstRenderMs,
            warm: summarize([firstRenderMs]),
            throughput: { documents: 1, docsPerSecond: 1000 / firstRenderMs },
            memory: peaks(),
            outputBytes: first.byteLength,
            gcBetweenSamples: gc !== undefined,
        }
    }
    const stats = await measure(
        async () => {
            do_not_optimize(await renderer.render(scenario))
        },
        {
            gc: gc ?? false,
            min_cpu_time: quick ? 250e6 : 2e9,
            ...(sampling === undefined
                ? {}
                : { min_samples: sampling.minSamples }),
        },
    )
    memory.sample()

    const documents =
        sampling === undefined ? (quick ? 20 : 200) : sampling.batch
    const batchStart = performance.now()
    for (let index = 0; index < documents; index += 1) {
        // oxlint-disable-next-line no-await-in-loop -- sequential throughput is the measured quantity
        do_not_optimize(await renderer.render(scenario))
        memory.sample()
    }
    const batchSeconds = (performance.now() - batchStart) / 1000

    return {
        setupMs,
        firstRenderMs,
        warm: summarize(stats.samples.map((ns) => ns / 1e6)),
        throughput: { documents, docsPerSecond: documents / batchSeconds },
        memory: peaks(),
        outputBytes: first.byteLength,
        gcBetweenSamples: gc !== undefined,
    }
}

const main = async (): Promise<void> => {
    const args = parseChildArgs(process.argv.slice(2))
    const scenario = scenarios[args.scenario]
    await scenario.prepare?.()
    const setupStart = performance.now()
    const adapter = await libraries[args.library].load()
    const renderer = await adapter.setup(await loadAssets())
    const setupMs = performance.now() - setupStart

    if (args.mode === 'once') {
        do_not_optimize(await renderer.render(scenario))
        process.stdout.write('RESULT {}\n')
        return
    }
    const result = await warmRun(
        renderer,
        scenario,
        setupMs,
        args.quick,
        args.out,
        libraries[args.library].heapProbe === true,
    )
    process.stdout.write(`RESULT ${JSON.stringify(result)}\n`)
}

try {
    await main()
} catch (error) {
    process.stderr.write(
        `${error instanceof Error ? (error.stack ?? error.message) : String(error)}\n`,
    )
    process.exitCode = 1
}
