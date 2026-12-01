import { isLibraryId } from '../adapters/index.ts'
import type {
    ConcurrencyJob,
    MassJob,
    ServerJob,
} from '../measure/Types/job.ts'

// Load children receive their job as one JSON argument (`--job <json>`)
// and print `RESULT <json>` (or `READY <port>` for the S13 server).

const isRecord = (value: unknown): value is Record<string, unknown> =>
    typeof value === 'object' && value !== null && !Array.isArray(value)

const isCount = (value: unknown): value is number =>
    typeof value === 'number' && Number.isInteger(value) && value >= 0

export const jobArgv = (
    job: MassJob | ConcurrencyJob | ServerJob,
): string[] => ['--job', JSON.stringify(job)]

export const parseJob = <T>(
    args: readonly string[],
    guard: (value: unknown) => value is T,
): T => {
    const index = args.indexOf('--job')
    const raw = index < 0 ? undefined : args[index + 1]
    if (raw === undefined) throw new Error('missing --job <json>')
    const job: unknown = JSON.parse(raw)
    if (!guard(job)) throw new Error(`invalid job: ${raw}`)
    return job
}

const hasLibrary = (value: Record<string, unknown>): boolean =>
    typeof value.library === 'string' && isLibraryId(value.library)

export const isMassJob = (value: unknown): value is MassJob =>
    isRecord(value) &&
    hasLibrary(value) &&
    isCount(value.workers) &&
    value.workers > 0 &&
    isCount(value.documents) &&
    Array.isArray(value.samples) &&
    value.samples.every(isCount) &&
    typeof value.outPrefix === 'string'

export const isConcurrencyJob = (value: unknown): value is ConcurrencyJob =>
    isRecord(value) &&
    hasLibrary(value) &&
    isCount(value.concurrency) &&
    value.concurrency > 0 &&
    isCount(value.renders) &&
    isCount(value.warmup) &&
    typeof value.out === 'string'

export const isServerJob = (value: unknown): value is ServerJob =>
    isRecord(value) && hasLibrary(value)
