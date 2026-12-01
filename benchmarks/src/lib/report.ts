import type { BenchmarkResults, RunRecord } from '../measure/Types/result.ts'
import { scenarios } from '../scenarios/index.ts'

export const formatMs = (value: number | undefined): string => {
    if (value === undefined || Number.isNaN(value)) return '–'
    return `${value.toFixed(value < 10 ? 2 : 1)} ms`
}

export const formatBytes = (value: number | undefined): string => {
    if (value === undefined || Number.isNaN(value)) return '–'
    if (value < 1024) return `${value} B`
    if (value < 1024 ** 2) return `${(value / 1024).toFixed(1)} KiB`
    return `${(value / 1024 ** 2).toFixed(1)} MiB`
}

const table = (header: readonly string[], rows: readonly string[][]): string =>
    [
        `| ${header.join(' | ')} |`,
        `| ${header.map(() => '---').join(' | ')} |`,
        ...rows.map((row) => `| ${row.join(' | ')} |`),
    ].join('\n')

const gateLabel = (record: RunRecord): string => {
    if (record.unsupported) return 'not supported'
    if (record.error) return 'error'
    if (!record.gate) return '–'
    return record.gate.passed ? 'pass' : 'FAIL'
}

const recordRow = (record: RunRecord): string[] => {
    const warm = record.warm
    return [
        record.library,
        record.runtime,
        gateLabel(record),
        formatMs(warm?.warm.medianMs),
        formatMs(warm?.warm.p95Ms),
        warm ? `${warm.throughput.docsPerSecond.toFixed(1)}` : '–',
        formatMs(record.cold?.medianMs),
        formatMs(warm?.firstRenderMs),
        formatBytes(warm?.memory.maxRssBytes),
        formatBytes(warm?.memory.heapUsedBytes),
        formatBytes(warm?.outputBytes),
    ]
}

/** One line per library that does not support the scenario yet. */
export const unsupportedNotes = (records: readonly RunRecord[]): string[] => {
    const reasons = new Map<string, string>()
    for (const record of records) {
        if (record.unsupported) reasons.set(record.library, record.unsupported)
    }
    return [...reasons].map(
        ([library, reason]) => `- ${library}: not supported yet (${reason})`,
    )
}

const checkRows = (records: readonly RunRecord[]): string[][] =>
    records.flatMap((record) => [
        ...(record.error
            ? [
                  [
                      record.library,
                      record.scenario,
                      record.runtime,
                      'run',
                      'error',
                      record.error,
                  ],
              ]
            : []),
        ...(record.gate?.checks ?? [])
            .filter((entry) => entry.status !== 'passed')
            .map((entry) => [
                record.library,
                record.scenario,
                record.runtime,
                entry.required ? entry.name : `${entry.name} (info)`,
                entry.status,
                entry.detail.replaceAll('|', '/'),
            ]),
    ])

/** RentnerPDF's authoring paths in S14, in the report's order. */
const authoringPaths = [
    ['rentnerpdf-factories', 'factories'],
    ['rentnerpdf', 'own JSX runtime'],
    ['rentnerpdf-react', 'React'],
] as const

const authoringScenarios = ['s2', 's4', 's12'] as const

const overhead = (
    median: number | undefined,
    base: number | undefined,
): string => {
    if (median === undefined || base === undefined || base === 0) return '–'
    const sign = median >= base ? '+' : '−'
    return `${sign}${formatMs(Math.abs(median - base))} (${(median / base).toFixed(2)}×)`
}

/**
 * S14: the same documents through the factories, the own JSX runtime and
 * React; empty when no authoring path besides the JSX runtime ran.
 */
export const authoringSection = (records: readonly RunRecord[]): string => {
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
            const find = (library: string): RunRecord | undefined =>
                records.find(
                    (record) =>
                        record.library === library &&
                        record.scenario === scenario &&
                        record.runtime === runtime,
                )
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

export const markdownReport = (results: BenchmarkResults): string => {
    const env = results.environment
    const runtimes = Object.entries(env.runtimes)
        .map(([name, version]) => `${name} ${version}`)
        .join(', ')
    const sections = Object.values(scenarios)
        .map((scenario) => {
            const records = results.records.filter(
                (record) => record.scenario === scenario.id,
            )
            if (records.length === 0) return ''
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
                ...(scenario.note === undefined
                    ? []
                    : ['', `> ${scenario.note}`]),
            ].join('\n')
        })
        .filter((section) => section !== '')
    const authoring = authoringSection(results.records)
    if (authoring !== '') sections.push(authoring)
    const checks = checkRows(results.records)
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
        table(
            ['Library', 'Package', 'Version', 'Install size', 'Packages'],
            results.libraries.map((library) => [
                library.id,
                library.packageName,
                library.version,
                formatBytes(library.installBytes),
                String(library.installPackages),
            ]),
        ),
        '',
        ...sections.flatMap((section) => [section, '']),
        '## Gate findings',
        '',
        checks.length === 0
            ? 'All checks passed.'
            : table(
                  [
                      'Library',
                      'Scenario',
                      'Runtime',
                      'Check',
                      'Status',
                      'Detail',
                  ],
                  checks,
              ),
        '',
        'Warm: median and p95 of renders in a warm process (mitata). Docs/s: sequential batch. Cold start: wall time of a fresh process that loads the library, sets it up and renders once. Peak RSS: `process.resourceUsage().maxRSS` of the warm process.',
        '',
    ].join('\n')
}
