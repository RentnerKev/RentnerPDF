import type {
    BenchmarkResults,
    PairRound,
    RunRecord,
    Runtime,
} from '../measure/Types/result.types.ts'
import { isRecord } from './record.ts'
import { percentile } from './stats.ts'

/** The scenarios whose native measurement a release pair repeats in turns. */
export const pairedScenarios = ['s8', 's13'] as const
export type PairedScenario = (typeof pairedScenarios)[number]

export function isPairedScenario(value: unknown): value is PairedScenario {
    return pairedScenarios.some((id) => id === value)
}

export function median(values: readonly number[]): number {
    return percentile(
        values.toSorted((a, b) => a - b),
        0.5,
    )
}

function medianValue(values: readonly unknown[]): unknown {
    const [first] = values
    if (values.every((value) => typeof value === 'number'))
        return median(values)
    if (isRecord(first) && values.every(isRecord)) {
        return Object.fromEntries(
            Object.keys(first).map((key) => [
                key,
                medianValue(values.map((value) => value[key])),
            ]),
        )
    }
    if (values.every((value) => value === first)) return first
    throw new Error('The rounds measured different workloads')
}

/** One point with the median of every figure; the workload must be the same. */
export function medianPoint<Point extends object>(
    points: readonly Point[],
): Point {
    if (points.length === 0) throw new Error('Expected at least one round')
    return medianValue(points) as Point
}

/** The baseline runs first in even rounds, the candidate in odd ones. */
export function roundOrder(round: number) {
    return round % 2 === 0
        ? (['baseline', 'candidate'] as const)
        : (['candidate', 'baseline'] as const)
}

/** The single measurement that one harness run of a round made. */
export function roundOf(
    result: BenchmarkResults,
    commit: string | null,
    first: boolean,
): PairRound {
    const [record, ...others] = result.records
    if (record === undefined || others.length > 0)
        throw new Error('Expected one measurement per round')
    if (result.environment.commit !== commit)
        throw new Error('A round measured another commit')
    if (record.error !== undefined || record.gate?.passed !== true)
        throw new Error(record.error ?? 'the correctness gate did not pass')
    const [batch, ...batches] = record.mass ?? []
    if (record.scenario === 's8' && batch && batches.length === 0)
        return { first, mass: batch }
    if (record.scenario === 's13' && record.server)
        return { first, server: record.server }
    throw new Error(`Unexpected measurement of ${record.scenario} in a round`)
}

function recordWithRounds(
    record: RunRecord,
    rounds: readonly PairRound[],
): RunRecord {
    if (record.scenario === 's13') {
        const servers = rounds.flatMap(({ server }) => server ?? [])
        return { ...record, server: medianPoint(servers), rounds }
    }
    const batch = medianPoint(rounds.flatMap(({ mass }) => mass ?? []))
    let replaced = 0
    const mass = record.mass?.map((point) => {
        if (
            point.documents !== batch.documents ||
            point.workers !== batch.workers ||
            point.eInvoice === true
        )
            return point
        replaced += 1
        return batch
    })
    if (mass === undefined || replaced !== 1)
        throw new Error('The rounds repeat no batch of the S8 record')
    return { ...record, mass, rounds }
}

/**
 * Adds the rounds of the native engine to a release's results and replaces
 * the figures that they repeat with their medians.
 */
export function withRounds(
    results: BenchmarkResults,
    scenario: PairedScenario,
    rounds: ReadonlyMap<Runtime, readonly PairRound[]>,
): BenchmarkResults {
    const missing = new Set(rounds.keys())
    const records = results.records.map((record) => {
        const own = rounds.get(record.runtime)
        if (
            record.scenario !== scenario ||
            record.library !== 'rentnerpdf' ||
            own === undefined
        )
            return record
        missing.delete(record.runtime)
        return recordWithRounds(record, own)
    })
    if (missing.size > 0)
        throw new Error(
            `No native ${scenario} record for ${[...missing].join(', ')}`,
        )
    return { ...results, records }
}
