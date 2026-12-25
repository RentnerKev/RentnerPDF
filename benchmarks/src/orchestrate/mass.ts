import { readFile } from 'node:fs/promises'
import { availableParallelism } from 'node:os'
import { join } from 'node:path'
import { libraries } from '../adapters/index.ts'
import type { LibraryId } from '../adapters/Types/adapter.types.ts'
import { combineGates, runGate } from '../lib/gate.ts'
import { batchScenario } from '../lib/invoice-batch.ts'
import { isMassPoint } from '../lib/results.ts'
import type { RunArgs } from '../lib/run-args.ts'
import type { MassJob } from '../measure/Types/job.types.ts'
import type {
    GateResult,
    MassPoint,
    RunRecord,
    Runtime,
} from '../measure/Types/result.types.ts'
import { massScenario, referenceMassRun } from '../scenarios/load.ts'
import type { MassPlan } from '../scenarios/Types/load.types.ts'
import { runJobPoint } from './job-point.ts'
import { childScripts, outDir } from './paths.ts'

interface MassRun {
    readonly workers: number
    readonly documents: number
    readonly eInvoice?: boolean
}

/** Only the long batch, with one worker per logical core. */
export function largeRuns(plan: MassPlan, cores: number): MassRun[] {
    return plan.largeBatch === undefined
        ? []
        : [{ workers: cores, documents: plan.largeBatch }]
}

/**
 * The S8 batches: the scaling curve, then the long batch with one worker
 * per logical core (fairness rule 4), then for libraries that embed
 * e-invoices (`eInvoice`) the e-invoice batches.
 */
export function massRuns(
    plan: MassPlan,
    cores: number,
    eInvoice = false,
): MassRun[] {
    return [
        ...plan.workers.map((workers) => ({
            workers,
            documents: plan.scalingBatch,
        })),
        ...largeRuns(plan, cores),
        ...(eInvoice
            ? plan.eInvoiceWorkers.map((workers) => ({
                  workers,
                  documents: plan.scalingBatch,
                  eInvoice,
              }))
            : []),
    ]
}

/** The batch of the fixed size, then the same with e-invoices. */
export function referenceRuns(eInvoice = false): MassRun[] {
    return [
        referenceMassRun,
        ...(eInvoice ? [{ ...referenceMassRun, eInvoice }] : []),
    ]
}

/**
 * S8: every batch in a fresh process; its first and last PDF pass the gate,
 * an e-invoice's with its embedded XML.
 */
export async function measureMass(
    library: LibraryId,
    runtime: Runtime,
    args: RunArgs,
): Promise<RunRecord> {
    const base = { library, scenario: massScenario.id, runtime }
    const plan = args.quick ? massScenario.quick : massScenario.full
    const points: MassPoint[] = []
    const gates: { label: string; gate: GateResult }[] = []
    const { eInvoice: writesEInvoices } = libraries[library]
    const runs = args.s8Reference
        ? referenceRuns(writesEInvoices)
        : args.s8Large
          ? largeRuns(plan, availableParallelism())
          : massRuns(plan, availableParallelism(), writesEInvoices)
    for (const run of runs) {
        const eInvoice = run.eInvoice === true
        const suffix = eInvoice ? '-e-invoice' : ''
        const label = `${run.workers}×${run.documents}${eInvoice ? ' e-invoice' : ''}`
        const job: MassJob = {
            library,
            workers: run.workers,
            documents: run.documents,
            samples: [0, run.documents - 1],
            outPrefix: join(
                outDir,
                `${library}-s8-${runtime}-${run.workers}w-${run.documents}${suffix}`,
            ),
            ...(eInvoice ? { eInvoice } : {}),
        }
        // eslint-disable-next-line no-await-in-loop -- measurements must never overlap
        const result = await runJobPoint(
            runtime,
            childScripts.mass,
            job,
            label,
            isMassPoint,
        )
        if ('error' in result) {
            return { ...base, mass: points, error: result.error }
        }
        points.push(result.point)
        for (const index of job.samples) {
            const path = `${job.outPrefix}-${index}.pdf`
            // eslint-disable-next-line no-await-in-loop -- one gate at a time keeps memory flat
            const bytes = new Uint8Array(await readFile(path))
            gates.push({
                label: `${label} #${index + 1}`,
                // eslint-disable-next-line no-await-in-loop -- see above
                gate: await runGate(
                    bytes,
                    path,
                    batchScenario(index, eInvoice),
                ),
            })
        }
    }
    return { ...base, mass: points, gate: combineGates(gates) }
}
