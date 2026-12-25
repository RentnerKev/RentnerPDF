import { runChild } from '../lib/child-process.ts'
import { jobArgv } from '../lib/jobs.ts'
import { childResult } from '../lib/results.ts'
import type { ConcurrencyJob, MassJob } from '../measure/Types/job.types.ts'
import type { Runtime } from '../measure/Types/result.types.ts'
import { childTimeoutMs, failure, harnessRoot } from './paths.ts'

/**
 * Runs one load job in a fresh child and reads its result point, or why
 * there is none: the child failed or printed no valid point. `label` names
 * the job in the error.
 */
export const runJobPoint = async <Point>(
    runtime: Runtime,
    script: string,
    job: MassJob | ConcurrencyJob,
    label: string,
    isPoint: (value: unknown) => value is Point,
): Promise<{ readonly point: Point } | { readonly error: string }> => {
    const outcome = await runChild(
        runtime,
        script,
        jobArgv(job),
        harnessRoot,
        childTimeoutMs(false),
    )
    if (outcome.code !== 0) {
        return { error: `${label}: ${failure(outcome, childTimeoutMs(false))}` }
    }
    const result = childResult(outcome.stdout)
    if ('error' in result) return { error: `${label}: ${result.error}` }
    const point = result.value
    if (!isPoint(point)) {
        return { error: `${label}: malformed result` }
    }
    return { point }
}
