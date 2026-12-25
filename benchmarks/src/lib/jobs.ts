import { isLibraryId } from '../adapters/index.ts'
import { flag } from './child-args.ts'
import { isRecord } from './record.ts'
import type {
    ConcurrencyJob,
    MassJob,
    ServerJob,
} from '../measure/Types/job.types.ts'

// Load children receive their job as one JSON argument (`--job <json>`)
// and print `RESULT <json>` (or `READY <port>` for the S13 server).

const isCount = (value: unknown): value is number =>
    typeof value === 'number' && Number.isInteger(value) && value >= 0

export const jobArgv = (
    job: MassJob | ConcurrencyJob | ServerJob,
): string[] => ['--job', JSON.stringify(job)]

export const parseJob = <T>(
    args: readonly string[],
    guard: (value: unknown) => value is T,
): T => {
    const raw = flag(args, 'job')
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
    typeof value.outPrefix === 'string' &&
    (value.eInvoice === undefined || typeof value.eInvoice === 'boolean')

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
