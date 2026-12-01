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
