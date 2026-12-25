import type {
    BenchmarkResults,
    LibraryInfo,
    RunRecord,
} from '../measure/Types/result.types.ts'
import {
    isDocumentScenarioId,
    scenarioIds,
    scenarios,
} from '../scenarios/index.ts'
import { loadScenarios } from '../scenarios/load.ts'
import type { Scenario } from '../scenarios/Types/scenario.types.ts'
import { formatBytes, formatMs, gateLabel, table } from './format.ts'
import { backendSection } from './report-backends.ts'
import { loadSection, referenceBatchComparison } from './report-load.ts'

/** Gate details quote whole paragraphs; the report keeps the start. */
const detailLength = 240

/** Free text as one Markdown table cell: one line, no column separator. */
function cell(value: string): string {
    return value.replaceAll(/\s*[\r\n]+\s*/g, ' ').replaceAll('|', '/')
}

function recordRow(record: RunRecord): string[] {
    const warm = record.warm
    return [
        record.library,
        record.runtime,
        gateLabel(record),
        formatMs(warm?.warm.medianMs),
        formatMs(warm?.warm.p95Ms),
        warm ? warm.throughput.docsPerSecond.toFixed(1) : '–',
        formatMs(record.cold?.medianMs),
        formatMs(warm?.firstRenderMs),
        formatBytes(warm?.memory.maxRssBytes),
        formatBytes(warm?.memory.heapUsedBytes),
        formatBytes(warm?.outputBytes),
    ]
}

/** One line per library that does not support the scenario yet. */
export function unsupportedNotes(records: readonly RunRecord[]): string[] {
    const reasons = new Map<string, string>()
    for (const record of records) {
        if (record.unsupported) reasons.set(record.library, record.unsupported)
    }
    return [...reasons].map(
        ([library, reason]) => `- ${library}: not supported yet (${reason})`,
    )
}

function checkRows(records: readonly RunRecord[]): string[][] {
    return records.flatMap((record) => [
        ...(record.error
            ? [
                  [
                      record.library,
                      record.scenario,
                      record.runtime,
                      'run',
                      'error',
                      cell(record.error),
                  ],
              ]
            : []),
        ...(record.gate?.checks ?? [])
            .filter((entry) => entry.status !== 'passed')
            .map((entry) => {
                const detail = cell(entry.detail)
                return [
                    record.library,
                    record.scenario,
                    record.runtime,
                    entry.required ? entry.name : `${entry.name} (info)`,
                    entry.status,
                    detail.length > detailLength
                        ? `${detail.slice(0, detailLength)}…`
                        : detail,
                ]
            }),
    ])
}

/** RentnerPDF's authoring paths in S14, in the report's order. */
const authoringPaths = [
    ['rentnerpdf-factories', 'factories'],
    ['rentnerpdf', 'own JSX runtime'],
    ['rentnerpdf-react', 'React'],
] as const

const authoringScenarios = ['s2', 's4', 's12'] as const

function overhead(
    median: number | undefined,
    base: number | undefined,
): string {
    if (median === undefined || base === undefined || base === 0) return '–'
    const sign = median >= base ? '+' : '−'
    return `${sign}${formatMs(Math.abs(median - base))} (${(median / base).toFixed(2)}×)`
}

/**
 * S14: the same documents through the factories, the own JSX runtime and
 * React; empty when no authoring path besides the JSX runtime ran.
 */
export function authoringSection(records: readonly RunRecord[]): string {
    const paths = new Set<string>(
        records.map((record) => record.library as string),
    )
    if (!paths.has('rentnerpdf-factories') && !paths.has('rentnerpdf-react')) {
        return ''
    }
    const rows: string[][] = []
    for (const scenario of authoringScenarios) {
        const runtimes = [
            ...new Set(
                records
                    .filter((record) => record.scenario === scenario)
                    .map((record) => record.runtime),
            ),
        ]
        for (const runtime of runtimes) {
            function find(library: string): RunRecord | undefined {
                return records.find(
                    (record) =>
                        record.library === library &&
                        record.scenario === scenario &&
                        record.runtime === runtime,
                )
            }
            const base = find('rentnerpdf-factories')?.warm?.warm.medianMs
            for (const [library, label] of authoringPaths) {
                const record = find(library)
                if (record === undefined) continue
                const warm = record.warm
                rows.push([
                    scenario.toUpperCase(),
                    runtime,
                    label,
                    gateLabel(record),
                    formatMs(warm?.warm.medianMs),
                    library === 'rentnerpdf-factories'
                        ? '–'
                        : overhead(warm?.warm.medianMs, base),
                    formatMs(warm?.firstRenderMs),
                    formatBytes(warm?.memory.renderHeapBytes),
                    formatBytes(warm?.memory.heapUsedBytes),
                    formatMs(record.cold?.medianMs),
                ])
            }
        }
    }
    if (rows.length === 0) return ''
    return [
        '## S14 – Authoring paths',
        '',
        "The S2 invoice and the S4/S12 ledgers through RentnerPDF's factories, its own JSX runtime and React (`@rentnerkev/pdf/react` with React's production build). Overhead: warm median above the factories. Render heap: JS heap of one render above the heap after a full GC, sampled every millisecond (Bun's JSC heap is not comparable with Node's V8 heap).",
        '',
        table(
            [
                'Scenario',
                'Runtime',
                'Path',
                'Gate',
                'Warm median',
                'Overhead',
                'First render',
                'Render heap',
                'Heap peak',
                'Cold start',
            ],
            rows,
        ),
    ].join('\n')
}

function documentSection(
    scenario: Scenario,
    records: readonly RunRecord[],
): string {
    const notes = unsupportedNotes(records)
    return [
        `## ${scenario.id.toUpperCase()} – ${scenario.title}`,
        '',
        table(
            [
                'Library',
                'Runtime',
                'Gate',
                'Warm median',
                'Warm p95',
                'Docs/s',
                'Cold start',
                'First render',
                'Peak RSS',
                'Heap peak',
                'File size',
            ],
            records.map(recordRow),
        ),
        ...(notes.length > 0 ? ['', ...notes] : []),
        ...(scenario.note === undefined ? [] : ['', `> ${scenario.note}`]),
    ].join('\n')
}

/** Every scenario that ran, in the report's order, then S10 and S14. */
function scenarioSections(records: readonly RunRecord[]): string[] {
    const sections = scenarioIds.map((id) => {
        const own = records.filter((record) => record.scenario === id)
        if (own.length === 0) return ''
        return isDocumentScenarioId(id)
            ? documentSection(scenarios[id], own)
            : loadSection(loadScenarios[id], own)
    })
    return [
        ...sections,
        backendSection(records),
        authoringSection(records),
    ].filter((section) => section !== '')
}

export function librariesTable(libraries: readonly LibraryInfo[]): string {
    return table(
        [
            'Library',
            'Package',
            'Version',
            'Install size',
            'Packages',
            'Reference engine',
        ],
        libraries.map((library) => [
            library.id,
            library.packageName,
            library.version,
            formatBytes(library.installBytes),
            String(library.installPackages),
            library.referenceEngine ?? '–',
        ]),
    )
}

/** Errors and every check that did not pass, informational ones included. */
function gateFindings(records: readonly RunRecord[]): string {
    const checks = checkRows(records)
    return checks.length === 0
        ? 'All checks passed.'
        : table(
              ['Library', 'Scenario', 'Runtime', 'Check', 'Status', 'Detail'],
              checks,
          )
}

const methodLine =
    'Warm: median and p95 of renders in a warm process (mitata). Docs/s: sequential batch. Cold start: wall time of a fresh process that loads the library, sets it up and renders once. Peak RSS: `process.resourceUsage().maxRSS` of the warm process.'

export function markdownReport(results: BenchmarkResults): string {
    const env = results.environment
    const runtimes = Object.entries(env.runtimes)
        .map(([name, version]) => `${name} ${version}`)
        .join(', ')
    const batch = referenceBatchComparison(results.records)
    return [
        '# Benchmark results',
        '',
        env.quick
            ? '> Quick run: short measurements for smoke tests. These numbers are not comparable.\n'
            : '',
        `${env.date} · commit ${env.commit?.slice(0, 7) ?? 'unknown'} · ${env.os} (${env.arch}) · ${env.cpu}, ${env.cores} logical cores, ${formatBytes(env.memoryBytes)} · ${runtimes}`,
        '',
        '## Libraries',
        '',
        librariesTable(results.libraries),
        '',
        ...(batch === '' ? [] : ['## Batch comparison', '', batch, '']),
        ...scenarioSections(results.records).flatMap((section) => [
            section,
            '',
        ]),
        '## Gate findings',
        '',
        gateFindings(results.records),
        '',
        methodLine,
        '',
    ].join('\n')
}
