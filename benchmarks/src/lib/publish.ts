import type {
    BenchmarkResults,
    LibraryInfo,
    RunRecord,
} from '../measure/Types/result.ts'
import { scenarioIds } from '../scenarios/index.ts'
import {
    formatBytes,
    formatMs,
    formatRate,
    gateLabel,
    table,
} from './format.ts'
import { losses } from './losses.ts'
import {
    gateFindings,
    librariesTable,
    methodLine,
    scenarioSections,
} from './report.ts'

// docs/benchmarks.md: the published report (06 – Performance, publication
// rules). It merges the results of the report workflow's jobs, each with
// its own runner, and leads with the maintainer's four focus areas.

export interface PublishOptions {
    /** Link to the raw JSON, relative to the generated document. */
    readonly rawData: string
    /** `https://github.com/<owner>/<repo>`, for the commit link. */
    readonly repository: string
    /**
     * Marks every number as preliminary: measured while features are still
     * being built; the final numbers come from the measuring phase before
     * the release candidate (maintainer decision, 01.12.2026).
     */
    readonly preliminary?: boolean
}

/** Scenarios of the report without a single record in `records`. */
export const missingScenarios = (records: readonly RunRecord[]): string[] => {
    const measured = new Set<string>(records.map((record) => record.scenario))
    return scenarioIds
        .filter((id) => !measured.has(id))
        .map((id) => id.toUpperCase())
}

const competitors = new Set([
    'react-pdf',
    'pdfmake',
    'rentnerpdf',
    'rentnerpdf-wasm',
])

const byScenario = (
    records: readonly RunRecord[],
    scenario: string,
): RunRecord[] =>
    records.filter(
        (record) =>
            record.scenario === scenario && competitors.has(record.library),
    )

const largeDocuments = (records: readonly RunRecord[]): string => {
    const rows = ['s12', 's11', 's4'].flatMap((scenario) =>
        byScenario(records, scenario).map((record) => [
            scenario.toUpperCase(),
            record.library,
            record.runtime,
            gateLabel(record),
            formatMs(record.warm?.warm.medianMs),
            formatBytes(record.warm?.memory.maxRssBytes),
            formatBytes(record.warm?.memory.heapUsedBytes),
            formatBytes(record.warm?.outputBytes),
        ]),
    )
    return table(
        [
            'Scenario',
            'Library',
            'Runtime',
            'Gate',
            'Warm median',
            'Peak RSS',
            'Heap peak',
            'File size',
        ],
        rows,
    )
}

const massGeneration = (records: readonly RunRecord[]): string => {
    const rows = byScenario(records, 's8').flatMap((record) => {
        const longest = record.mass?.toSorted(
            (a, b) => b.documents - a.documents || b.workers - a.workers,
        )[0]
        return [
            [
                record.library,
                record.runtime,
                gateLabel(record),
                longest === undefined
                    ? '–'
                    : `${longest.workers} × ${longest.documents.toLocaleString('en-US')}`,
                formatRate(longest?.docsPerSecond),
                formatMs(longest?.cpuMsPerDocument),
                formatBytes(longest?.maxRssBytes),
            ],
        ]
    })
    return table(
        [
            'Library',
            'Runtime',
            'Gate',
            'Workers × invoices',
            'Docs/s',
            'CPU per doc',
            'Peak RSS',
        ],
        rows,
    )
}

const eventLoop = (records: readonly RunRecord[]): string =>
    table(
        [
            'Library',
            'Runtime',
            'Gate',
            'Timer drift p99',
            'Timer drift max',
            '/health p99',
            'PDFs/s',
        ],
        byScenario(records, 's13').map((record) => [
            record.library,
            record.runtime,
            gateLabel(record),
            formatMs(record.server?.drift.p99Ms),
            formatMs(record.server?.drift.maxMs),
            formatMs(record.server?.health.p99Ms),
            formatRate(record.server?.pdfsPerSecond),
        ]),
    )

const peakMemory = (records: readonly RunRecord[]): string => {
    const scenarios = ['s1', 's2', 's3', 's4', 's5', 's11', 's12']
    const libraries = [...competitors]
    const runtimes = [...new Set(records.map((record) => record.runtime))]
    const rows = runtimes.flatMap((runtime) =>
        scenarios
            .filter((scenario) =>
                records.some(
                    (record) =>
                        record.scenario === scenario &&
                        record.runtime === runtime,
                ),
            )
            .map((scenario) =>
                [scenario.toUpperCase(), runtime].concat(
                    libraries.map((library) => {
                        const record = records.find(
                            (entry) =>
                                entry.scenario === scenario &&
                                entry.runtime === runtime &&
                                entry.library === library,
                        )
                        if (record === undefined) return '–'
                        if (record.unsupported) return 'not supported'
                        if (record.error) return 'error'
                        return formatBytes(record.warm?.memory.maxRssBytes)
                    }),
                ),
            ),
    )
    return table(['Scenario', 'Runtime', ...libraries], rows)
}

const environmentRows = (results: readonly BenchmarkResults[]): string[][] =>
    results.map((result) => {
        const env = result.environment
        const scenarios = [
            ...new Set(result.records.map((record) => record.scenario)),
        ].toSorted((a, b) => scenarioIds.indexOf(a) - scenarioIds.indexOf(b))
        return [
            scenarios.map((id) => id.toUpperCase()).join(', '),
            env.ci?.image ?? '–',
            `${env.os} (${env.arch})`,
            `${env.cpu}, ${env.cores} logical cores`,
            formatBytes(env.memoryBytes),
            Object.entries(env.runtimes)
                .map(([name, version]) => `${name} ${version}`)
                .join(', '),
            env.date.slice(0, 16).replace('T', ' '),
        ]
    })

const mergedLibraries = (
    results: readonly BenchmarkResults[],
): LibraryInfo[] => {
    const seen = new Map<string, LibraryInfo>()
    for (const library of results.flatMap((result) => result.libraries)) {
        if (!seen.has(library.id)) seen.set(library.id, library)
    }
    return [...seen.values()]
}

export const publishedReport = (
    results: readonly BenchmarkResults[],
    options: PublishOptions,
): string => {
    const first = results[0]
    if (first === undefined) throw new Error('no results to publish')
    const records = results.flatMap((result) => result.records)
    const commit = first.environment.commit
    const commits = new Set(results.map((result) => result.environment.commit))
    if (commits.size > 1) {
        throw new Error('the results come from different commits')
    }
    const quick = results.some((result) => result.environment.quick)
    const runUrl = first.environment.ci?.runUrl
    const date = first.environment.date.slice(0, 10)
    const lost = losses(records, mergedLibraries(results))
    const missing = missingScenarios(records)
    return [
        '# Benchmarks',
        '',
        ...(options.preliminary === true
            ? [
                  '> **Preliminary numbers.** Measured while features are still being built; the final numbers are measured before the release candidate, after Phase 6 (maintainer decision, 01.12.2026).',
                  '',
              ]
            : []),
        '> **Hosted-runner numbers.** These results come from GitHub-hosted runners (shared virtual machines), not from the dedicated benchmark machine of [D-12](planning/06-performance.md#d-12--benchmark-infrastructure), which does not exist yet. Compare libraries within one table; absolute numbers move between runs and runner generations.',
        ...(quick
            ? [
                  '',
                  '> **Quick run.** Short measurements for smoke tests; these numbers are not comparable.',
              ]
            : []),
        '',
        ...(missing.length === 0
            ? []
            : [
                  `Not measured in this run: ${missing.join(', ')}. Their sections are missing below.`,
                  '',
              ]),
        `Generated on ${date} from commit [\`${commit?.slice(0, 7) ?? 'unknown'}\`](${options.repository}/commit/${commit ?? ''})${runUrl === undefined ? '' : ` by [this workflow run](${runUrl})`}. Raw data: [${options.rawData}](${options.rawData}). Method, fairness rules and metrics: [06 – Performance](planning/06-performance.md) and the [harness README](../benchmarks/README.md). This file is generated by \`bun run bench:publish\`; do not edit it by hand.`,
        '',
        '## Focus areas',
        '',
        '### Large business documents',
        '',
        largeDocuments(records),
        '',
        '### Parallel mass generation (S8, longest batch)',
        '',
        massGeneration(records),
        '',
        '### Event-loop blocking (S13)',
        '',
        eventLoop(records),
        '',
        '### Peak RSS per scenario',
        '',
        peakMemory(records),
        '',
        '## Where RentnerPDF loses',
        '',
        lost.length === 0
            ? 'No measured case where React-PDF or pdfmake beats RentnerPDF (native or WebAssembly).'
            : [
                  'Every measured case where React-PDF or pdfmake beats RentnerPDF on its native or WebAssembly engine (fairness rule 8):',
                  '',
                  ...lost,
              ].join('\n'),
        '',
        '## Environment',
        '',
        'Each job of the report workflow ran on its own runner; the libraries of one scenario always ran on the same machine, one process at a time.',
        '',
        table(
            [
                'Scenarios',
                'Runner image',
                'OS',
                'CPU',
                'Memory',
                'Runtimes',
                'Started (UTC)',
            ],
            environmentRows(results),
        ),
        '',
        '## Libraries',
        '',
        librariesTable(mergedLibraries(results)),
        '',
        ...scenarioSections(records).flatMap((section) => [section, '']),
        '## Gate findings',
        '',
        gateFindings(records),
        '',
        methodLine,
        '',
    ].join('\n')
}
