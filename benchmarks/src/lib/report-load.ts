import type {
    LatencySummary,
    MassPoint,
    Parallelism,
    RunRecord,
} from '../measure/Types/result.types.ts'
import {
    concurrencyScenario,
    massScenario,
    referenceMassRun,
    serverScenario,
} from '../scenarios/load.ts'
import type { LoadScenario } from '../scenarios/Types/load.types.ts'
import {
    eInvoiceBatches,
    extraCpu,
    plainBatches,
    plainCounterpart,
    plainRatio,
} from './e-invoice-batches.ts'
import {
    formatBytes,
    formatMs,
    formatRate,
    formatRatio,
    gateLabel,
    known,
    table,
} from './format.ts'
import { referenceMassPoint } from './results.ts'

// Report sections of the load scenarios S8, S9 and S13.

/** Records that were not measured: one row with the reason. */
function unmeasured(record: RunRecord, columns: number): string[] {
    return [
        record.library,
        record.runtime,
        gateLabel(record),
        ...Array.from({ length: columns - 3 }, () => '–'),
    ]
}

function heading(scenario: LoadScenario): string {
    return `## ${scenario.id.toUpperCase()} – ${scenario.title}`
}

function notes(scenario: LoadScenario, records: readonly RunRecord[]) {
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
 * size and kind (plain or e-invoice), and the efficiency (speedup per
 * worker).
 */
export function scaling(
    point: MassPoint,
    points: readonly MassPoint[],
): string {
    const single = points.find(
        (entry) =>
            entry.workers === 1 &&
            entry.documents === point.documents &&
            (entry.eInvoice === true) === (point.eInvoice === true),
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

function batchChart(
    title: string,
    unit: string,
    bars: readonly { library: string; value: number }[],
): string {
    const upperBound = Math.ceil(
        Math.max(...bars.map(({ value }) => value)) * 1.1,
    )
    const labels = bars.map(({ library }) => JSON.stringify(library)).join(', ')
    return [
        '```mermaid',
        'xychart-beta',
        `    title "${title}"`,
        `    x-axis [${labels}]`,
        `    y-axis "${unit}" 0 --> ${upperBound}`,
        `    bar [${bars.map(({ value }) => value.toFixed(2)).join(', ')}]`,
        '```',
    ].join('\n')
}

/** Fixed batch comparisons within a single benchmark invocation. */
export function referenceBatchComparison(
    records: readonly RunRecord[],
): string {
    const entries = records.flatMap((record) => {
        if (record.scenario !== 's8' || gateLabel(record) !== 'pass') return []
        const point = referenceMassPoint(record)
        return point === undefined ? [] : [{ record, point }]
    })
    if (entries.length === 0) return ''
    const baseline = new Map(
        entries
            .filter(({ record }) => record.library === 'rentnerpdf')
            .map(({ record, point }) => [record.runtime, point]),
    )
    const nodeEntries = entries.filter(
        ({ record }) => record.runtime === 'node',
    )
    const charts =
        nodeEntries.length < 2
            ? []
            : [
                  batchChart(
                      'Node.js batch throughput',
                      'Invoices per second',
                      nodeEntries.map(({ record, point }) => ({
                          library: record.library,
                          value: point.docsPerSecond,
                      })),
                  ),
                  '',
                  batchChart(
                      'Node.js batch peak RSS',
                      'MiB',
                      nodeEntries.map(({ record, point }) => ({
                          library: record.library,
                          value: point.maxRssBytes / 1024 ** 2,
                      })),
                  ),
              ]
    const { workers, documents } = referenceMassRun
    return [
        `### S8 fixed batch · ${documents.toLocaleString('en-US')} invoices, ${workers} workers`,
        '',
        'Ratios use concurrent RentnerPDF `render()` as the baseline within each runtime. Peak RSS includes setup and all workers.',
        '',
        table(
            [
                'Library',
                'Runtime',
                'Docs/s',
                'Throughput ratio',
                'Peak RSS',
                'Peak RSS ratio',
                'RSS before batch',
            ],
            entries.map(({ record, point }) => {
                const base = baseline.get(record.runtime)
                return [
                    record.library,
                    record.runtime,
                    formatRate(point.docsPerSecond),
                    formatRatio(point.docsPerSecond, base?.docsPerSecond),
                    formatBytes(point.maxRssBytes),
                    formatRatio(point.maxRssBytes, base?.maxRssBytes),
                    formatBytes(point.readyRssBytes),
                ]
            }),
        ),
        ...(charts.length === 0 ? [] : ['', ...charts]),
    ].join('\n')
}

/**
 * The e-invoice batches next to the plain batch of the same size and
 * parallelism, or no lines when no library rendered any; libraries with
 * plain batches only are named.
 */
function eInvoiceSection(records: readonly RunRecord[]): string[] {
    const rows = records.flatMap((record) => {
        const points = record.mass ?? []
        return eInvoiceBatches(points).map((point) => {
            const plain = plainCounterpart(point, points)
            return [
                record.library,
                record.runtime,
                parallelismLabel[point.parallelism],
                String(point.workers),
                point.documents.toLocaleString('en-US'),
                formatRate(point.docsPerSecond),
                plainRatio(point, plain),
                formatMs(point.cpuMsPerDocument),
                extraCpu(point, plain),
                formatBytes(point.maxRssBytes),
            ]
        })
    })
    if (rows.length === 0) return []
    const plainOnly = new Set(
        records
            .filter(
                ({ mass }) =>
                    mass !== undefined &&
                    mass.length > 0 &&
                    eInvoiceBatches(mass).length === 0,
            )
            .map(({ library }) => library),
    )
    return [
        '',
        '### S8 e-invoices',
        '',
        table(
            [
                'Library',
                'Runtime',
                'Parallelism',
                'Workers',
                'Invoices',
                'Docs/s',
                'Docs/s vs plain',
                'CPU per doc',
                'Extra CPU per doc',
                'Peak RSS',
            ],
            rows,
        ),
        ...(plainOnly.size === 0
            ? []
            : ['', `Plain batches only: ${[...plainOnly].join(', ')}.`]),
        '',
        'Each invoice embeds its Factur-X XML (profile EN 16931) through `eInvoice` on `Document`, in a PDF/A-3b file, validated as the measured build validates it. Docs/s vs plain and extra CPU per doc compare each batch with the plain batch of the same size and parallelism in the same run.',
    ]
}

export function massSection(records: readonly RunRecord[]): string {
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
    const rows = records.flatMap((record) => {
        const points = plainBatches(record.mass ?? [])
        return points.length === 0
            ? [unmeasured(record, header.length)]
            : points.map((point) => [
                  record.library,
                  record.runtime,
                  gateLabel(record),
                  parallelismLabel[point.parallelism],
                  String(point.workers),
                  point.documents.toLocaleString('en-US'),
                  formatRate(point.docsPerSecond),
                  scaling(point, points),
                  formatMs(point.cpuMsPerDocument),
                  formatBytes(point.maxRssBytes),
                  formatBytes(point.readyRssBytes),
              ])
    })
    return [
        heading(massScenario),
        '',
        table(header, rows),
        ...notes(massScenario, records),
        '',
        'Speedup: docs/s over the single-worker batch of the same size; efficiency: speedup per worker. CPU per doc: user and system time of the whole process (all threads) during the batch. Peak RSS: `maxRSS` of the process, setup included.',
        ...eInvoiceSection(records),
    ].join('\n')
}

function latency(summary: LatencySummary | undefined): string[] {
    return [
        formatMs(summary?.p50Ms),
        formatMs(summary?.p99Ms),
        formatMs(summary?.maxMs),
    ]
}

function concurrencySection(records: readonly RunRecord[]): string {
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

export function serverSection(records: readonly RunRecord[]): string {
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
export function loadSection(
    scenario: LoadScenario,
    records: readonly RunRecord[],
): string {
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
