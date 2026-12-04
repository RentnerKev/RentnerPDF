import { readFile } from 'node:fs/promises'
import { availableParallelism } from 'node:os'
import { join } from 'node:path'
import type { LibraryId } from '../adapters/Types/adapter.ts'
import { runChild } from '../lib/child-process.ts'
import { combineGates, runGate } from '../lib/gate.ts'
import { batchScenario } from '../lib/invoice-batch.ts'
import { jobArgv } from '../lib/jobs.ts'
import { isMassPoint, resultLine } from '../lib/results.ts'
import type { RunArgs } from '../lib/run-args.ts'
import type { MassJob } from '../measure/Types/job.ts'
import type {
    GateResult,
    MassPoint,
    RunRecord,
    Runtime,
} from '../measure/Types/result.ts'
import { massScenario, referenceMassRun } from '../scenarios/load.ts'
import type { MassPlan } from '../scenarios/Types/load.ts'
import {
    childScripts,
    childTimeoutMs,
    failure,
    harnessRoot,
    outDir,
} from './paths.ts'

export interface MassRun {
    readonly workers: number
    readonly documents: number
}

/**
 * The S8 batches: the scaling curve, then the long batch with one worker
 * per logical core (fairness rule 4).
 */
export const massRuns = (plan: MassPlan, cores: number): MassRun[] => [
    ...plan.workers.map((workers) => ({
        workers,
        documents: plan.scalingBatch,
    })),
    ...(plan.largeBatch === undefined
        ? []
        : [{ workers: cores, documents: plan.largeBatch }]),
]

/** S8: every batch in a fresh process; its first and last PDF pass the gate. */
export const measureMass = async (
    library: LibraryId,
    runtime: Runtime,
    args: RunArgs,
): Promise<RunRecord> => {
    const base = { library, scenario: massScenario.id, runtime }
    const plan = args.quick ? massScenario.quick : massScenario.full
    const points: MassPoint[] = []
    const gates: { label: string; gate: GateResult }[] = []
    const runs = args.s8Reference
        ? [referenceMassRun]
        : massRuns(plan, availableParallelism())
    for (const run of runs) {
        const label = `${run.workers}×${run.documents}`
        const job: MassJob = {
            library,
            workers: run.workers,
            documents: run.documents,
            samples: [0, run.documents - 1],
            outPrefix: join(
                outDir,
                `${library}-s8-${runtime}-${run.workers}w-${run.documents}`,
            ),
        }
        // oxlint-disable-next-line no-await-in-loop -- measurements must never overlap
        const outcome = await runChild(
            runtime,
            childScripts.mass,
            jobArgv(job),
            harnessRoot,
            childTimeoutMs(false),
        )
        if (outcome.code !== 0) {
            return {
                ...base,
                mass: points,
                error: `${label}: ${failure(outcome, childTimeoutMs(false))}`,
            }
        }
        const point = resultLine(outcome.stdout)
        if (!isMassPoint(point)) {
            return {
                ...base,
                mass: points,
                error: `${label}: malformed result`,
            }
        }
        points.push(point)
        for (const index of job.samples) {
            const path = `${job.outPrefix}-${index}.pdf`
            // oxlint-disable-next-line no-await-in-loop -- one gate at a time keeps memory flat
            const bytes = new Uint8Array(await readFile(path))
            gates.push({
                label: `${label} #${index + 1}`,
                // oxlint-disable-next-line no-await-in-loop -- see above
                gate: await runGate(bytes, path, batchScenario(index)),
            })
        }
    }
    return { ...base, mass: points, gate: combineGates(gates) }
}
