import { competitorIds } from '../adapters/index.ts'
import type { LibraryId } from '../adapters/Types/adapter.ts'
import type { LibraryInfo, RunRecord } from '../measure/Types/result.ts'
import { formatBytes, formatMs, formatRate, known } from './format.ts'

// Fairness rule 8: every result where another library beats RentnerPDF,
// found automatically so the published report cannot leave one out.

/** RentnerPDF's engines measured against the other libraries. */
const ours: ReadonlySet<LibraryId> = new Set([
    'rentnerpdf',
    'rentnerpdf-wasm',
    'rentnerpdf-batch',
])
const theirs: ReadonlySet<LibraryId> = new Set(competitorIds)

interface Comparison {
    readonly label: string
    /** `lower` when a smaller value is better (time, memory, size). */
    readonly better: 'lower' | 'higher'
    readonly format: (value: number) => string
    readonly values: (record: RunRecord) => ReadonlyMap<string, number>
}

/** An S8 batch: `4 workers × 10,000`. */
const batch = (workers: number, documents: number): string =>
    `${workers} ${workers === 1 ? 'worker' : 'workers'} × ${documents.toLocaleString('en-US')}`

const single = (
    value: number | null | undefined,
): ReadonlyMap<string, number> =>
    known(value) ? new Map([['', value]]) : new Map()

const comparisons: readonly Comparison[] = [
    {
        label: 'warm median',
        better: 'lower',
        format: formatMs,
        values: (record) => single(record.warm?.warm.medianMs),
    },
    {
        label: 'cold start',
        better: 'lower',
        format: formatMs,
        values: (record) => single(record.cold?.medianMs),
    },
    {
        label: 'peak RSS',
        better: 'lower',
        format: formatBytes,
        values: (record) => single(record.warm?.memory.maxRssBytes),
    },
    {
        label: 'file size',
        better: 'lower',
        format: formatBytes,
        values: (record) => single(record.warm?.outputBytes),
    },
    {
        label: 'docs/s',
        better: 'higher',
        format: formatRate,
        values: (record) =>
            new Map(
                (record.mass ?? []).map((point) => [
                    batch(point.workers, point.documents),
                    point.docsPerSecond,
                ]),
            ),
    },
    {
        label: 'peak RSS',
        better: 'lower',
        format: formatBytes,
        values: (record) =>
            new Map(
                (record.mass ?? []).map((point) => [
                    batch(point.workers, point.documents),
                    point.maxRssBytes,
                ]),
            ),
    },
    {
        label: 'docs/s',
        better: 'higher',
        format: formatRate,
        values: (record) =>
            new Map(
                (record.concurrency ?? []).map((point) => [
                    `N = ${point.concurrency}`,
                    point.docsPerSecond,
                ]),
            ),
    },
    {
        label: 'latency p99',
        better: 'lower',
        format: formatMs,
        values: (record) =>
            new Map(
                (record.concurrency ?? []).map((point) => [
                    `N = ${point.concurrency}`,
                    point.latency.p99Ms,
                ]),
            ),
    },
    {
        label: 'PDFs/s',
        better: 'higher',
        format: formatRate,
        values: (record) => single(record.server?.pdfsPerSecond),
    },
    {
        label: 'timer drift p99',
        better: 'lower',
        format: formatMs,
        values: (record) => single(record.server?.drift.p99Ms),
    },
]

const measured = (record: RunRecord | undefined): record is RunRecord =>
    record !== undefined &&
    !record.error &&
    !record.unsupported &&
    record.gate?.passed === true

/** One line per metric where another library beats a RentnerPDF engine. */
export const losses = (
    records: readonly RunRecord[],
    libraries: readonly LibraryInfo[],
): string[] => {
    const lines: string[] = []
    const find = (library: LibraryId, scenario: string, runtime: string) =>
        records.find(
            (record) =>
                record.library === library &&
                record.scenario === scenario &&
                record.runtime === runtime,
        )
    for (const own of records.filter(
        (record) => ours.has(record.library) && measured(record),
    )) {
        for (const other of theirs) {
            const rival = find(other, own.scenario, own.runtime)
            if (!measured(rival)) continue
            for (const comparison of comparisons) {
                const ownValues = comparison.values(own)
                for (const [point, rivalValue] of comparison.values(rival)) {
                    const ownValue = ownValues.get(point)
                    if (ownValue === undefined) continue
                    const lost =
                        comparison.better === 'lower'
                            ? rivalValue < ownValue
                            : rivalValue > ownValue
                    if (!lost) continue
                    lines.push(
                        `- ${own.scenario.toUpperCase()} (${own.runtime}${point === '' ? '' : `, ${point}`}): ${comparison.label} of ${other} ${comparison.format(rivalValue)}, ${own.library} ${comparison.format(ownValue)}`,
                    )
                }
            }
        }
    }
    for (const own of libraries.filter(
        (library) => ours.has(library.id) && library.id !== 'rentnerpdf-batch',
    )) {
        for (const rival of libraries.filter((library) =>
            theirs.has(library.id),
        )) {
            if (
                known(rival.installBytes) &&
                known(own.installBytes) &&
                rival.installBytes < own.installBytes
            ) {
                lines.push(
                    `- Install size: ${rival.id} ${formatBytes(rival.installBytes)}, ${own.id} ${formatBytes(own.installBytes)}`,
                )
            }
        }
    }
    return lines
}
