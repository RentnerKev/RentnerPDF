import { readFile } from 'node:fs/promises'
import { join } from 'node:path'
import type { LibraryId } from '../adapters/Types/adapter.types.ts'
import { childArgv } from '../lib/child-args.ts'
import { runChild } from '../lib/child-process.ts'
import { runGate } from '../lib/gate.ts'
import { childResult, isWarmResult } from '../lib/results.ts'
import type { RunArgs } from '../lib/run-args.ts'
import { summarize } from '../lib/stats.ts'
import type {
    RunRecord,
    Runtime,
    TimeSummary,
} from '../measure/Types/result.types.ts'
import { scenarios } from '../scenarios/index.ts'
import type { DocumentScenarioId } from '../scenarios/Types/scenario.types.ts'
import {
    childScripts,
    childTimeoutMs,
    failure,
    harnessRoot,
    outDir,
} from './paths.ts'

const coldStart = async (
    runtime: Runtime,
    args: string[],
    runs: number,
    timeoutMs: number,
): Promise<TimeSummary> => {
    // One discarded run warms the OS file cache, as hyperfine's --warmup does.
    const durations: number[] = []
    for (let index = 0; index <= runs; index += 1) {
        // eslint-disable-next-line no-await-in-loop -- cold starts are timed one process at a time
        const outcome = await runChild(
            runtime,
            childScripts.document,
            args,
            harnessRoot,
            timeoutMs,
        )
        if (outcome.code !== 0) throw new Error(failure(outcome, timeoutMs))
        if (index > 0) durations.push(outcome.wallMs)
    }
    return summarize(durations)
}

/**
 * A document scenario: a warm process (mitata samples, batch, memory), the
 * correctness gate on its first PDF, then cold starts in fresh processes.
 */
export const measureDocument = async (
    library: LibraryId,
    scenario: DocumentScenarioId,
    runtime: Runtime,
    args: RunArgs,
): Promise<RunRecord> => {
    const base = { library, scenario, runtime }
    const out = join(outDir, `${library}-${scenario}-${runtime}.pdf`)
    const { sampling, timeLimitMs } = scenarios[scenario]
    const timeoutMs = timeLimitMs ?? childTimeoutMs(sampling !== undefined)
    const warmOutcome = await runChild(
        runtime,
        childScripts.document,
        childArgv({ library, scenario, mode: 'warm', quick: args.quick, out }),
        harnessRoot,
        timeoutMs,
    )
    if (warmOutcome.code !== 0) {
        return { ...base, error: failure(warmOutcome, timeoutMs) }
    }
    const result = childResult(warmOutcome.stdout)
    if ('error' in result) return { ...base, error: result.error }
    const warm = result.value
    if (!isWarmResult(warm)) return { ...base, error: 'malformed child result' }
    const gate = await runGate(
        new Uint8Array(await readFile(out)),
        out,
        scenarios[scenario],
        library,
    )
    const coldRuns =
        sampling === undefined
            ? args.coldRuns
            : args.quick
              ? 0
              : Math.min(args.coldRuns, sampling.coldRuns)
    if (coldRuns === 0) return { ...base, warm, gate }
    try {
        const cold = await coldStart(
            runtime,
            childArgv({ library, scenario, mode: 'once', quick: args.quick }),
            coldRuns,
            timeoutMs,
        )
        return { ...base, warm, gate, cold }
    } catch (error) {
        return { ...base, warm, gate, error: `cold start: ${String(error)}` }
    }
}
