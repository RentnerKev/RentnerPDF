import type {
    LatencySummary,
    MassPoint,
    Parallelism,
    RunRecord,
} from '../measure/Types/result.ts'
import {
    concurrencyScenario,
    massScenario,
    serverScenario,
} from '../scenarios/load.ts'
import type { LoadScenario } from '../scenarios/Types/load.ts'
import {
    formatBytes,
    formatMs,
    formatRate,
    gateLabel,
    known,
    table,
} from './format.ts'

// Report sections of the load scenarios S8, S9 and S13.

/** Records that were not measured: one row with the reason. */
const unmeasured = (record: RunRecord, columns: number): string[] => [
    record.library,
    record.runtime,
    gateLabel(record),
    ...Array.from({ length: columns - 3 }, () => '–'),
]

const heading = (scenario: LoadScenario): string =>
    `## ${scenario.id.toUpperCase()} – ${scenario.title}`

const notes = (scenario: LoadScenario, records: readonly RunRecord[]) => {
    const errors = records
        .filter((record) => record.error)
        .map(
            (record) =>
                `- ${record.library} (${record.runtime}): ${record.error}`,
        )
    const unsupported = [
        ...new Map(
            records
                .filter((record) => record.unsupported)
                .map((record) => [record.library, record.unsupported]),
        ),
    ].map(([library, reason]) => `- ${library}: not supported (${reason})`)
    return [
        ...(errors.length + unsupported.length > 0
            ? ['', ...errors, ...unsupported]
            : []),
        ...(scenario.note === undefined ? [] : ['', `> ${scenario.note}`]),
    ]
}

/**
 * Speedup of `point` over the record's single-worker batch of the same
 * size, and the efficiency (speedup per worker).
 */
export const scaling = (
    point: MassPoint,
    points: readonly MassPoint[],
): string => {
    const single = points.find(
        (entry) => entry.workers === 1 && entry.documents === point.documents,
    )
    if (single === undefined || point.workers === 1) return '–'
    const speedup = point.docsPerSecond / single.docsPerSecond
    if (!known(speedup)) return '–'
    return `${speedup.toFixed(2)}× (${Math.round((speedup / point.workers) * 100)} %)`
}

const parallelismLabel: Record<Parallelism, string> = {
    async: 'concurrent render()',
    'render-many': 'renderMany()',
    workers: 'worker_threads',
}

export const massSection = (records: readonly RunRecord[]): string => {
    const header = [
        'Library',
        'Runtime',
        'Gate',
        'Parallelism',
        'Workers',
        'Invoices',
        'Docs/s',
        'Speedup (efficiency)',
        'CPU per doc',
        'Peak RSS',
        'RSS before batch',
    ]
    const rows = records.flatMap((record) =>
        record.mass === undefined || record.mass.length === 0
            ? [unmeasured(record, header.length)]
            : record.mass.map((point) => [
                  record.library,
                  record.runtime,
                  gateLabel(record),
                  parallelismLabel[point.parallelism],
                  String(point.workers),
                  point.documents.toLocaleString('en-US'),
                  formatRate(point.docsPerSecond),
                  scaling(point, record.mass ?? []),
                  formatMs(point.cpuMsPerDocument),
                  formatBytes(point.maxRssBytes),
                  formatBytes(point.readyRssBytes),
              ]),
    )
    return [
        heading(massScenario),
        '',
        table(header, rows),
        ...notes(massScenario, records),
        '',
        'Speedup: docs/s over the single-worker batch of the same size; efficiency: speedup per worker. CPU per doc: user and system time of the whole process (all threads) during the batch. Peak RSS: `maxRSS` of the process, setup included.',
    ].join('\n')
}

const latency = (summary: LatencySummary | undefined): string[] => [
    formatMs(summary?.p50Ms),
    formatMs(summary?.p99Ms),
    formatMs(summary?.maxMs),
]

export const concurrencySection = (records: readonly RunRecord[]): string => {
    const header = [
        'Library',
        'Runtime',
        'Gate',
        'N',
        'Renders',
        'Docs/s',
        'Latency p50',
        'Latency p99',
        'Latency max',
        'Peak RSS',
    ]
    const rows = records.flatMap((record) =>
        record.concurrency === undefined || record.concurrency.length === 0
            ? [unmeasured(record, header.length)]
            : record.concurrency.map((point) => [
                  record.library,
                  record.runtime,
                  gateLabel(record),
                  String(point.concurrency),
                  String(point.documents),
                  formatRate(point.docsPerSecond),
                  ...latency(point.latency),
                  formatBytes(point.maxRssBytes),
              ]),
    )
    return [
        heading(concurrencyScenario),
        '',
        table(header, rows),
        ...notes(concurrencyScenario, records),
    ].join('\n')
}

export const serverSection = (records: readonly RunRecord[]): string => {
    const header = [
        'Library',
        'Runtime',
        'Gate',
        'Server',
        'PDFs/s',
        'Drift p50',
        'Drift p99',
        'Drift max',
        'Loop delay p99',
        'Loop delay max',
        '/health p50',
        '/health p99',
        'Invoice p99',
        'Peak RSS',
    ]
    const rows = records.map((record) => {
        const server = record.server
        if (server === undefined) return unmeasured(record, header.length)
        return [
            record.library,
            record.runtime,
            gateLabel(record),
            `${server.server}, ${server.concurrency} in flight`,
            formatRate(server.pdfsPerSecond),
            ...latency(server.drift),
            formatMs(server.eventLoopDelay?.p99Ms),
            formatMs(server.eventLoopDelay?.maxMs),
            formatMs(server.health.p50Ms),
            formatMs(server.health.p99Ms),
            formatMs(server.invoiceLatency.p99Ms),
            formatBytes(server.maxRssBytes),
        ]
    })
    return [
        heading(serverScenario),
        '',
        table(header, rows),
        ...notes(serverScenario, records),
        '',
        'Drift: lateness of a 1 ms timer chain in the server process. Loop delay: `monitorEventLoopDelay` (Node.js only). /health: latency of the probe while the invoices render. Invoice p99: latency of `/invoice` under load.',
    ].join('\n')
}

/** The section of a load scenario, or an empty string without records. */
export const loadSection = (
    scenario: LoadScenario,
    records: readonly RunRecord[],
): string => {
    if (records.length === 0) return ''
    switch (scenario.kind) {
        case 'mass':
            return massSection(records)
        case 'concurrency':
            return concurrencySection(records)
        case 'server':
            return serverSection(records)
    }
}
