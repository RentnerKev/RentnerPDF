import type { RunRecord } from '../measure/Types/result.types.ts'
import { scenarioIds } from '../scenarios/index.ts'
import { plainBatches } from './e-invoice-batches.ts'
import {
    formatBytes,
    formatMs,
    formatRate,
    formatRatio,
    gateLabel,
    table,
} from './format.ts'

// S10: the same scenarios on the native and the WebAssembly engine.

interface Metric {
    readonly label: string
    readonly value: (record: RunRecord) => number | undefined
    readonly format: (value: number | undefined) => string
}

function largestBatch(record: RunRecord) {
    return plainBatches(record.mass ?? []).toSorted(
        (a, b) => b.documents - a.documents || b.workers - a.workers,
    )[0]
}

function highestLevel(record: RunRecord) {
    return record.concurrency?.toSorted(
        (a, b) => b.concurrency - a.concurrency,
    )[0]
}

const documentMetrics: readonly Metric[] = [
    {
        label: 'warm median',
        value: (record) => record.warm?.warm.medianMs,
        format: formatMs,
    },
    {
        label: 'peak RSS',
        value: (record) => record.warm?.memory.maxRssBytes,
        format: formatBytes,
    },
]

const loadMetrics: Partial<Record<string, readonly Metric[]>> = {
    s8: [
        {
            label: 'docs/s, longest batch',
            value: (record) => largestBatch(record)?.docsPerSecond,
            format: formatRate,
        },
        {
            label: 'peak RSS, longest batch',
            value: (record) => largestBatch(record)?.maxRssBytes,
            format: formatBytes,
        },
    ],
    s9: [
        {
            label: 'docs/s, highest N',
            value: (record) => highestLevel(record)?.docsPerSecond,
            format: formatRate,
        },
        {
            label: 'latency p99, highest N',
            value: (record) => highestLevel(record)?.latency.p99Ms,
            format: formatMs,
        },
    ],
    s13: [
        {
            label: 'PDFs/s',
            value: (record) => record.server?.pdfsPerSecond,
            format: formatRate,
        },
        {
            label: 'timer drift p99',
            value: (record) => record.server?.drift.p99Ms,
            format: formatMs,
        },
    ],
}

/**
 * Native against WebAssembly for every scenario and runtime that ran both;
 * empty when `rentnerpdf-wasm` did not run.
 */
export function backendSection(records: readonly RunRecord[]): string {
    function find(library: string, scenario: string, runtime: string) {
        return records.find(
            (record) =>
                record.library === library &&
                record.scenario === scenario &&
                record.runtime === runtime,
        )
    }
    const rows: string[][] = []
    for (const scenario of scenarioIds) {
        const runtimes = [
            ...new Set(
                records
                    .filter(
                        (record) =>
                            record.scenario === scenario &&
                            record.library === 'rentnerpdf-wasm',
                    )
                    .map((record) => record.runtime),
            ),
        ]
        for (const runtime of runtimes) {
            const native = find('rentnerpdf', scenario, runtime)
            const wasm = find('rentnerpdf-wasm', scenario, runtime)
            if (native === undefined || wasm === undefined) continue
            const gates = `${gateLabel(native)} / ${gateLabel(wasm)}`
            for (const metric of loadMetrics[scenario] ?? documentMetrics) {
                const nativeValue = metric.value(native)
                const wasmValue = metric.value(wasm)
                rows.push([
                    scenario.toUpperCase(),
                    runtime,
                    gates,
                    metric.label,
                    metric.format(nativeValue),
                    metric.format(wasmValue),
                    formatRatio(wasmValue, nativeValue),
                ])
            }
            const memory = wasm.warm?.memory.wasmMemoryBytes
            if (memory !== undefined) {
                rows.push([
                    scenario.toUpperCase(),
                    runtime,
                    gates,
                    'WASM linear memory',
                    '–',
                    formatBytes(memory),
                    '–',
                ])
            }
        }
    }
    if (rows.length === 0) return ''
    return [
        '## S10 – Native vs WebAssembly',
        '',
        "The same components (`rentnerpdf`) on the native engine and on the WebAssembly engine (`rentnerpdf-wasm`, `createEngine({ backend: 'wasm' })`). Ratio: WebAssembly over native. WASM linear memory: the instance's memory after the last render; it never shrinks, so it is the peak. In S8 the WebAssembly engine runs in a `worker_threads` pool, since it renders on the calling thread.",
        '',
        table(
            [
                'Scenario',
                'Runtime',
                'Gate (native / WASM)',
                'Metric',
                'Native',
                'WebAssembly',
                'Ratio',
            ],
            rows,
        ),
    ].join('\n')
}
