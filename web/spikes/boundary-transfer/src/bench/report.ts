import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'

import type { BackendId } from '../bindings/Types/binding.types.ts'
import type { CandidateId } from '../encoders/Types/encoder.types.ts'
import { scenarios } from '../generators/scenarios.ts'
import type { ScenarioId } from '../generators/Types/scenario.types.ts'
import { resultsDir } from '../paths.ts'
import type {
    CodeSize,
    ColdSample,
    Environment,
    HeapSample,
    JsonParserResult,
    PairedResult,
    PayloadSize,
    Phase,
    RuntimeId,
    WarmResult,
} from './Types/bench.types.ts'

/**
 * Turns `results/*.json` into Markdown tables (`results/report.md`) and
 * evaluates the D-06 decision rule. Usage: `bun src/bench/report.ts`.
 */

const candidateIds: CandidateId[] = [
    'json',
    'json-bytes',
    'columnar',
    'binary',
    'msgpack',
    'object',
]
const shippable: CandidateId[] = ['json', 'json-bytes', 'columnar', 'binary']
const labels: Record<CandidateId, string> = {
    json: 'a JSON',
    'json-bytes': "a' JSON bytes",
    columnar: 'b JSON+columnar',
    binary: 'c binary',
    msgpack: 'MessagePack (ref.)',
    object: 'N-API objects (ref.)',
}
const scenarioLabel = new Map(scenarios.map((s) => [s.id, s.label]))
const largeScenarios: ScenarioId[] = [
    'nodes-100k',
    's4-table',
    's12-ledger',
    's8-batch',
]
const lanes: { runtime: RuntimeId; backend: BackendId }[] = [
    { runtime: 'node', backend: 'native' },
    { runtime: 'bun', backend: 'native' },
    { runtime: 'node', backend: 'wasm' },
    { runtime: 'bun', backend: 'wasm' },
]
const laneName = (lane: (typeof lanes)[number]): string =>
    `${lane.runtime === 'node' ? 'Node.js' : 'Bun'} ${lane.backend}`

function read<T>(name: string): T | undefined {
    const path = join(resultsDir, `${name}.json`)
    return existsSync(path)
        ? (JSON.parse(readFileSync(path, 'utf8')) as T)
        : undefined
}

function median(values: readonly number[]): number {
    const sorted = values.toSorted((a, b) => a - b)
    const middle = sorted.length >> 1
    return sorted.length % 2
        ? sorted[middle]!
        : (sorted[middle - 1]! + sorted[middle]!) / 2
}

function ms(value: number): string {
    if (value < 1) return value.toFixed(3)
    if (value < 10) return value.toFixed(2)
    if (value < 100) return value.toFixed(1)
    return value.toFixed(0)
}

const kb = (bytes: number): string =>
    bytes >= 1024 * 1024
        ? `${(bytes / 1024 / 1024).toFixed(2)} MiB`
        : `${(bytes / 1024).toFixed(1)} KiB`

const mib = (bytes: number): string => (bytes / 1024 / 1024).toFixed(1)

const markdownRow = (cells: string[]): string => `| ${cells.join(' | ')} |`

/** A table row: a label followed by the value cells. */
const row = (label: string, cells: string[]): string[] => [label, ...cells]

function table(header: string[], rows: string[][]): string {
    return [
        markdownRow(header),
        markdownRow(header.map((_, index) => (index === 0 ? '---' : '---:'))),
        ...rows.map(markdownRow),
    ].join('\n')
}

/** Median over rounds of the per-process median and p95 (ns → ms). */
interface Aggregate {
    median: number
    p95: number
    spread: number
}

const warm = read<WarmResult[]>('warm') ?? []
const warmIndex = new Map<string, WarmResult[]>()
for (const result of warm) {
    const key = [
        result.runtime,
        result.backend,
        result.candidate,
        result.scenario,
        result.phase,
    ].join('|')
    warmIndex.set(key, [...(warmIndex.get(key) ?? []), result])
}

function aggregate(
    runtime: RuntimeId,
    backend: BackendId,
    candidate: CandidateId,
    scenario: ScenarioId,
    phase: Phase,
): Aggregate | undefined {
    const rounds = warmIndex.get(
        [runtime, backend, candidate, scenario, phase].join('|'),
    )
    if (!rounds?.length) return undefined
    const medians = rounds.map((round) => round.median / 1e6)
    const middle = median(medians)
    return {
        median: middle,
        p95: median(rounds.map((round) => round.p95 / 1e6)),
        spread: (Math.max(...medians) - Math.min(...medians)) / middle,
    }
}

const cell = (value: Aggregate | undefined): string =>
    value ? `${ms(value.median)} (${ms(value.p95)})` : '–'

const sections: string[] = []

const environment = read<Environment>('environment')
if (environment) {
    sections.push(
        '## Environment',
        table(
            ['Item', 'Value'],
            [
                ['Date', environment.date],
                ['OS', environment.os],
                [
                    'CPU',
                    `${environment.cpu} (${environment.cores} logical cores)`,
                ],
                ['Memory', `${environment.memoryGb} GB`],
                ['Node.js', environment.node],
                ['Bun', environment.bun],
                ['Rust', environment.rustc],
                ['napi-rs', environment.napi],
                ['wasm-bindgen', environment.wasmBindgen],
            ],
        ),
    )
}

if (warm.length > 0) {
    sections.push(
        '## End to end (build + encode + cross + decode), median (p95) in ms',
    )
    for (const lane of lanes) {
        const ids = candidateIds.filter(
            (id) => lane.backend === 'native' || id !== 'object',
        )
        sections.push(
            `### ${laneName(lane)}`,
            table(
                ['Scenario', ...ids.map((id) => labels[id])],
                scenarios.map((scenario) =>
                    row(
                        scenario.label,
                        ids.map((id) =>
                            cell(
                                aggregate(
                                    lane.runtime,
                                    lane.backend,
                                    id,
                                    scenario.id,
                                    'e2e',
                                ),
                            ),
                        ),
                    ),
                ),
            ),
        )
    }

    sections.push('## Phases, median in ms')
    const phases: Phase[] = ['build', 'encode', 'cross', 'decode', 'e2e']
    for (const scenario of largeScenarios) {
        for (const lane of lanes) {
            const ids = candidateIds.filter(
                (id) => lane.backend === 'native' || id !== 'object',
            )
            sections.push(
                `### ${scenarioLabel.get(scenario)} – ${laneName(lane)}`,
                table(
                    ['Candidate', ...phases],
                    ids.map((id) =>
                        row(
                            labels[id],
                            phases.map((phase) => {
                                const value = aggregate(
                                    lane.runtime,
                                    lane.backend,
                                    id,
                                    scenario,
                                    phase,
                                )
                                return value ? ms(value.median) : '–'
                            }),
                        ),
                    ),
                ),
            )
        }
    }

    const spreads = [...warmIndex.keys()].map((key) => {
        const [runtime, backend, candidate, scenario, phase] = key.split(
            '|',
        ) as [RuntimeId, BackendId, CandidateId, ScenarioId, Phase]
        return (
            aggregate(runtime, backend, candidate, scenario, phase)?.spread ?? 0
        )
    })
    sections.push(
        `Round-to-round spread of the medians (max − min) / median: median ${(median(spreads) * 100).toFixed(0)} %, 90th percentile ${(spreads.toSorted((a, b) => a - b)[Math.floor(spreads.length * 0.9)]! * 100).toFixed(0)} % over ${spreads.length} measurements.`,
    )
}

type Lane = (typeof lanes)[number]

/**
 * D-06 rule on large documents: the fastest shippable candidate, everything
 * within 10 % of it, and the binary advantage over the best JSON-based
 * candidate (positive = binary faster). `value` is lower-is-better.
 */
function decisionTable(
    value: (
        lane: Lane,
        id: CandidateId,
        scenario: ScenarioId,
    ) => number | undefined,
    format: (value: number) => string,
): string {
    const rows: string[][] = []
    for (const scenario of largeScenarios) {
        for (const lane of lanes) {
            const values = shippable.flatMap((id) => {
                const measured = value(lane, id, scenario)
                return measured === undefined ? [] : [{ id, value: measured }]
            })
            if (values.length === 0) continue
            const fastest = values.reduce((best, entry) =>
                entry.value < best.value ? entry : best,
            )
            const within = values
                .filter((entry) => entry.value <= fastest.value * 1.1)
                .map((entry) => labels[entry.id])
            const bestJson = Math.min(
                ...values
                    .filter((entry) => entry.id !== 'binary')
                    .map((entry) => entry.value),
            )
            const binary = values.find((entry) => entry.id === 'binary')
            rows.push([
                scenarioLabel.get(scenario) ?? scenario,
                laneName(lane),
                `${labels[fastest.id]} ${format(fastest.value)}`,
                within.join(', '),
                binary
                    ? `${(((bestJson - binary.value) / bestJson) * 100).toFixed(0)} %`
                    : '–',
            ])
        }
    }
    return table(
        ['Scenario', 'Lane', 'Fastest', 'Within 10 %', 'c vs best a/b'],
        rows,
    )
}

const paired = read<PairedResult[]>('paired') ?? []

function pairedValue(
    lane: Lane,
    id: CandidateId,
    scenario: ScenarioId,
): { median: number; ratio: number; p25: number; p75: number } | undefined {
    const runs = paired.filter(
        (entry) =>
            entry.runtime === lane.runtime &&
            entry.backend === lane.backend &&
            entry.candidate === id &&
            entry.scenario === scenario,
    )
    if (runs.length === 0) return undefined
    return {
        median: median(runs.map((entry) => entry.median / 1e6)),
        ratio: median(runs.map((entry) => entry.ratio)),
        p25: median(runs.map((entry) => entry.ratioP25)),
        p75: median(runs.map((entry) => entry.ratioP75)),
    }
}

if (paired.length > 0) {
    sections.push(
        '## End to end, paired (primary), median ms and median ratio to a',
        'All candidates alternate inside one process per lane (rotating order, full GC before each run, two fresh processes per lane). The ratio is the median of per-trial ratios against JSON (a); [p25–p75] shows its spread.',
    )
    for (const lane of lanes) {
        const ids = candidateIds.filter(
            (id) => lane.backend === 'native' || id !== 'object',
        )
        sections.push(
            `### ${laneName(lane)}`,
            table(
                ['Scenario', ...ids.map((id) => labels[id])],
                scenarios.map((scenario) =>
                    row(
                        scenario.label,
                        ids.map((id) => {
                            const value = pairedValue(lane, id, scenario.id)
                            return value
                                ? `${ms(value.median)} ×${value.ratio.toFixed(2)} [${value.p25.toFixed(2)}–${value.p75.toFixed(2)}]`
                                : '–'
                        }),
                    ),
                ),
            ),
        )
    }
    sections.push(
        '## Decision rule on the paired end-to-end ratios',
        decisionTable(
            (lane, id, scenario) => pairedValue(lane, id, scenario)?.ratio,
            (ratio) => `×${ratio.toFixed(2)}`,
        ),
    )
}

if (warm.length > 0) {
    sections.push(
        '## Decision rule on the separate-process end-to-end medians',
        decisionTable(
            (lane, id, scenario) =>
                aggregate(lane.runtime, lane.backend, id, scenario, 'e2e')
                    ?.median,
            ms,
        ),
    )
}

const sizes = read<{ payloads: PayloadSize[]; code: CodeSize[] }>('sizes')
if (sizes) {
    const payloadIds = candidateIds.filter((id) => id !== 'object')
    sections.push(
        '## Payload size crossing the boundary',
        table(
            ['Scenario', ...payloadIds.map((id) => labels[id])],
            scenarios.map((scenario) =>
                row(
                    scenario.label,
                    payloadIds.map((id) => {
                        const size = sizes.payloads.find(
                            (entry) =>
                                entry.scenario === scenario.id &&
                                entry.candidate === id,
                        )
                        return size ? kb(size.bytes) : '–'
                    }),
                ),
            ),
        ),
        '## Code size',
        table(
            ['Artifact', 'Kind', 'Bytes', 'gzip'],
            sizes.code.map((entry) => [
                entry.name,
                entry.kind,
                String(entry.bytes),
                String(entry.gzip),
            ]),
        ),
    )
}

const parsers = read<JsonParserResult[]>('json-parsers')
if (parsers) {
    const names: JsonParserResult['parser'][] = [
        'serde_json',
        'sonic-rs',
        'simd-json',
    ]
    sections.push(
        '## Rust JSON parsers (native, decode + consume only), median ms (MB/s)',
        table(
            ['Input', ...names],
            scenarios.map((scenario) =>
                row(
                    scenario.label,
                    names.map((name) => {
                        const entry = parsers.find(
                            (result) =>
                                result.input === scenario.id &&
                                result.parser === name,
                        )
                        return entry
                            ? `${ms(entry.medianMs)} (${Math.round(entry.bytes / 1e6 / (entry.medianMs / 1e3))})`
                            : '–'
                    }),
                ),
            ),
        ),
    )
}

const heap = read<HeapSample[]>('heap')
if (heap) {
    sections.push(
        '## Memory (median of fresh processes)',
        'Tree = live JS tree after construction; peak = highest heapUsed + arrayBuffers above the post-GC baseline while encoding and decoding; WASM = linear memory after the run.',
    )
    for (const lane of lanes) {
        const ids = candidateIds.filter(
            (id) => lane.backend === 'native' || id !== 'object',
        )
        sections.push(
            `### ${laneName(lane)} – peak (tree) in MiB${lane.backend === 'wasm' ? ', WASM linear memory' : ''}`,
            table(
                ['Scenario', ...ids.map((id) => labels[id])],
                scenarios.map((scenario) =>
                    row(
                        scenario.label,
                        ids.map((id) => {
                            const samples = heap.filter(
                                (sample) =>
                                    sample.runtime === lane.runtime &&
                                    sample.backend === lane.backend &&
                                    sample.candidate === id &&
                                    sample.scenario === scenario.id,
                            )
                            if (samples.length === 0) return '–'
                            const peak = mib(median(samples.map((s) => s.peak)))
                            const tree = mib(median(samples.map((s) => s.tree)))
                            const wasm = samples[0]!.wasmMemory
                            return wasm === undefined
                                ? `${peak} (${tree})`
                                : `${peak} (${tree}), ${mib(median(samples.map((s) => s.wasmMemory ?? 0)))}`
                        }),
                    ),
                ),
            ),
        )
    }
}

const cold = read<ColdSample[]>('cold')
if (cold) {
    sections.push(
        '## Cold runs (fresh process), median ms: load / first / second run',
    )
    const coldScenarios = [...new Set(cold.map((sample) => sample.scenario))]
    for (const lane of lanes) {
        const ids = candidateIds.filter(
            (id) => lane.backend === 'native' || id !== 'object',
        )
        sections.push(
            `### ${laneName(lane)}`,
            table(
                ['Scenario', ...ids.map((id) => labels[id])],
                coldScenarios.map((scenario) =>
                    row(
                        scenarioLabel.get(scenario) ?? scenario,
                        ids.map((id) => {
                            const samples = cold.filter(
                                (sample) =>
                                    sample.runtime === lane.runtime &&
                                    sample.backend === lane.backend &&
                                    sample.candidate === id &&
                                    sample.scenario === scenario,
                            )
                            if (samples.length === 0) return '–'
                            return [
                                median(samples.map((s) => s.loadMs)),
                                median(samples.map((s) => s.firstMs)),
                                median(samples.map((s) => s.secondMs)),
                            ]
                                .map(ms)
                                .join(' / ')
                        }),
                    ),
                ),
            ),
        )
    }
}

const report = `# Spike C raw report\n\nGenerated by \`bun src/bench/report.ts\` from \`results/*.json\`.\n\n${sections.join('\n\n')}\n`
writeFileSync(join(resultsDir, 'report.md'), report)
console.log(report)
