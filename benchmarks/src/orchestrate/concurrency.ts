import { readFile } from 'node:fs/promises'
import { join } from 'node:path'
import type { LibraryId } from '../adapters/Types/adapter.types.ts'
import { combineGates, runGate } from '../lib/gate.ts'
import { isConcurrencyPoint } from '../lib/results.ts'
import type { RunArgs } from '../lib/run-args.ts'
import type { ConcurrencyJob } from '../measure/Types/job.types.ts'
import type {
    ConcurrencyPoint,
    GateResult,
    RunRecord,
    Runtime,
} from '../measure/Types/result.types.ts'
import { invoiceScenario } from '../scenarios/invoice.ts'
import { concurrencyScenario } from '../scenarios/load.ts'
import { runJobPoint } from './job-point.ts'
import { childScripts, outDir } from './paths.ts'

/** S9: every concurrency level in a fresh process; its first PDF passes the gate. */
export const measureConcurrency = async (
    library: LibraryId,
    runtime: Runtime,
    args: RunArgs,
): Promise<RunRecord> => {
    const base = { library, scenario: concurrencyScenario.id, runtime }
    const plan = args.quick
        ? concurrencyScenario.quick
        : concurrencyScenario.full
    const points: ConcurrencyPoint[] = []
    const gates: { label: string; gate: GateResult }[] = []
    for (const level of plan.levels) {
        const label = `N=${level}`
        const job: ConcurrencyJob = {
            library,
            concurrency: level,
            renders: plan.renders(level),
            warmup: plan.warmup,
            out: join(outDir, `${library}-s9-${runtime}-${level}.pdf`),
        }
        // eslint-disable-next-line no-await-in-loop -- measurements must never overlap
        const result = await runJobPoint(
            runtime,
            childScripts.concurrency,
            job,
            label,
            isConcurrencyPoint,
        )
        if ('error' in result) {
            return { ...base, concurrency: points, error: result.error }
        }
        points.push(result.point)
        // eslint-disable-next-line no-await-in-loop -- one gate at a time
        const bytes = new Uint8Array(await readFile(job.out))
        gates.push({
            label,
            // eslint-disable-next-line no-await-in-loop -- see above
            gate: await runGate(bytes, job.out, invoiceScenario),
        })
    }
    return { ...base, concurrency: points, gate: combineGates(gates) }
}
