import type {
    Environment,
    MassPoint,
    RunRecord,
} from '../measure/Types/result.types.ts'
import {
    isDocumentScenarioId,
    scenarioIds,
    scenarios,
} from '../scenarios/index.ts'
import { loadScenarios } from '../scenarios/load.ts'
import type { ScenarioId } from '../scenarios/Types/scenario.types.ts'
import {
    eInvoiceBatches,
    extraCpu,
    plainBatches,
    plainCounterpart,
    plainRatio,
} from './e-invoice-batches.ts'
import { formatBytes, formatMs, formatRate, known, table } from './format.ts'
import {
    archivedReadmeReference,
    focusAreas,
    focusValue,
    publishedReadmeReferences,
    publishedRunnerProjection,
    referenceVersions,
    s13ReadmeProjection,
} from './publish-focus.ts'
import { publishedViewer } from './publish-viewer.ts'
import {
    coreWarnings,
    pairedCandidate,
    pairedRoundsSection,
} from './publish-pairs.ts'
import {
    pairByKey,
    type Pair,
    type ReleaseComparison,
} from './release-comparison.ts'
import {
    isConcurrencyPoint,
    isMassPoint,
    isServerMeasurement,
    isWarmResult,
} from './results.ts'

interface Measurement {
    readonly workload: string[]
    readonly values: string[]
}

function columns(id: ScenarioId): string[] {
    switch (id) {
        case 's8':
            return [
                'Invoices',
                'Parallel renders',
                'Mode',
                'Docs/s',
                'CPU per invoice',
                'Peak RSS',
            ]
        case 's9':
            return [
                'Concurrency',
                'Invoices',
                'Docs/s',
                'Latency p50',
                'Latency p99',
                'Peak RSS',
            ]
        case 's13':
            return [
                'Concurrency',
                'Timer drift p99',
                'Health p99',
                'Invoice p99',
                'PDFs/s',
                'Peak RSS',
            ]
        default:
            return [
                'Warm median',
                'Warm p95',
                'Docs/s',
                'Cold median',
                'Peak RSS',
                'PDF size',
            ]
    }
}

/** Invoices, parallel renders and mode of an S8 batch. */
function batchWorkload(point: MassPoint): string[] {
    return [
        point.documents.toLocaleString('en-US'),
        String(point.workers),
        point.parallelism === 'async'
            ? 'Async'
            : point.parallelism === 'workers'
              ? 'Workers'
              : 'renderMany',
    ]
}

function bySize(a: MassPoint, b: MassPoint): number {
    return a.documents - b.documents || a.workers - b.workers
}

/** Runtime and engine of a release record. */
function releaseLabels({ runtime, library }: RunRecord): string[] {
    return [
        runtime === 'node' ? 'Node.js' : 'Bun',
        library === 'rentnerpdf' ? 'Native' : 'WASM',
    ]
}

function measurements(record: RunRecord): Measurement[] {
    if (
        record.scenario === 's8' &&
        record.mass?.length &&
        record.mass.every(isMassPoint)
    ) {
        return plainBatches(record.mass)
            .toSorted(bySize)
            .map((point) => ({
                workload: batchWorkload(point),
                values: [
                    formatRate(point.docsPerSecond),
                    formatMs(point.cpuMsPerDocument),
                    formatBytes(point.maxRssBytes),
                ],
            }))
    }
    if (
        record.scenario === 's9' &&
        record.concurrency?.length &&
        record.concurrency.every(isConcurrencyPoint)
    ) {
        return record.concurrency
            .toSorted((a, b) => a.concurrency - b.concurrency)
            .map((point) => ({
                workload: [
                    String(point.concurrency),
                    point.documents.toLocaleString('en-US'),
                ],
                values: [
                    formatRate(point.docsPerSecond),
                    formatMs(point.latency.p50Ms),
                    formatMs(point.latency.p99Ms),
                    formatBytes(point.maxRssBytes),
                ],
            }))
    }
    const server = record.server
    if (
        record.scenario === 's13' &&
        server &&
        isServerMeasurement(server) &&
        server.server ===
            (record.runtime === 'bun' ? 'Bun.serve' : 'node:http') &&
        known(server.concurrency) &&
        known(server.pdfsPerSecond)
    ) {
        return [
            {
                workload: [String(server.concurrency)],
                values: [
                    formatMs(server.drift.p99Ms),
                    formatMs(server.health?.p99Ms),
                    formatMs(server.invoiceLatency?.p99Ms),
                    formatRate(server.pdfsPerSecond),
                    formatBytes(server.maxRssBytes),
                ],
            },
        ]
    }
    const warm = record.warm
    if (
        isDocumentScenarioId(record.scenario) &&
        isWarmResult(warm) &&
        known(warm.warm.p95Ms)
    ) {
        return [
            {
                workload: [],
                values: [
                    formatMs(warm.warm.medianMs),
                    formatMs(warm.warm.p95Ms),
                    formatRate(warm.throughput.docsPerSecond),
                    formatMs(record.cold?.medianMs),
                    formatBytes(warm.memory.maxRssBytes),
                    formatBytes(warm.outputBytes),
                ],
            },
        ]
    }
    throw new Error(
        `Missing measurements for ${record.scenario}/${record.runtime}/${record.library}`,
    )
}

function comparisonRows({ baseline, candidate }: Pair<RunRecord>): string[][] {
    const context = `${baseline.scenario}/${baseline.runtime}/${baseline.library}`
    if (baseline.cold?.samples !== candidate.cold?.samples) {
        throw new Error(`Cold sample counts differ for ${context}`)
    }
    const points = pairByKey(
        {
            baseline: measurements(baseline),
            candidate: measurements(candidate),
        },
        ({ workload }) => workload.join('/'),
        `workload in ${context}`,
    )
    return points.map((point) =>
        releaseLabels(baseline).concat(
            point.baseline.workload,
            point.baseline.values.map(
                (value, index) => `${value} → ${point.candidate.values[index]}`,
            ),
        ),
    )
}

/** The figures of an e-invoice batch and its comparison with the plain one. */
function eInvoiceValues(point: MassPoint, record: RunRecord): string[] {
    const plain = plainCounterpart(point, record.mass ?? [])
    return [
        formatRate(point.docsPerSecond),
        plainRatio(point, plain),
        formatMs(point.cpuMsPerDocument),
        extraCpu(point, plain),
        formatBytes(point.maxRssBytes),
    ]
}

/** The e-invoice batches of both releases, paired like the plain ones. */
function eInvoiceRows({ baseline, candidate }: Pair<RunRecord>): string[][] {
    const before = eInvoiceBatches(baseline.mass ?? [])
    const after = eInvoiceBatches(candidate.mass ?? [])
    if (before.length + after.length === 0) return []
    const context = `${baseline.scenario}/${baseline.runtime}/${baseline.library}`
    return pairByKey(
        {
            baseline: before.toSorted(bySize),
            candidate: after,
        },
        (point) => batchWorkload(point).join('/'),
        `e-invoice workload in ${context}`,
    ).map((point) => {
        const values = eInvoiceValues(point.candidate, candidate)
        return releaseLabels(baseline).concat(
            batchWorkload(point.baseline),
            eInvoiceValues(point.baseline, baseline).map(
                (value, index) => `${value} → ${values[index]}`,
            ),
        )
    })
}

/** The S8 e-invoice table of the release report, if both releases ran it. */
function eInvoiceTable(pairs: readonly Pair<RunRecord>[]): string[] {
    const rows = pairs.flatMap(eInvoiceRows)
    if (rows.length === 0) return []
    return [
        '### S8 e-invoices',
        '',
        'Each invoice in these batches embeds its Factur-X XML (profile EN 16931) through `eInvoice` on `Document`, in a PDF/A-3b file, checked by the validation that the release applies to every invoice it writes. Docs/s vs plain and extra CPU per invoice compare each batch with the plain batch of the same size and parallel renders in the same run; their change between the releases is the change in what writing, checking and embedding the XML costs.',
        '',
        table(
            [
                'Runtime',
                'Engine',
                'Invoices',
                'Parallel renders',
                'Mode',
                'Docs/s',
                'Docs/s vs plain',
                'CPU per invoice',
                'Extra CPU per invoice',
                'Peak RSS',
            ],
            rows,
        ),
        '',
    ]
}

export function releaseLinks(
    comparison: ReleaseComparison,
    repository: string,
): string {
    const commits = [comparison.baseline, comparison.candidate].map(
        ({ version, commit }) =>
            `[v${version} (\`${commit.slice(0, 7)}\`)](${repository}/commit/${commit})`,
    )
    return [
        ...commits,
        ...(comparison.mode === 'published' && comparison.baselineRunUrl
            ? [`[Published baseline run](${comparison.baselineRunUrl})`]
            : []),
        ...(comparison.runUrl ? [`[Benchmark run](${comparison.runUrl})`] : []),
    ].join(' · ')
}

function environmentDetails(env: Environment): string[] {
    return [
        env.ci?.image ?? env.os,
        env.arch,
        `${env.cpu} (${env.availableCores ?? env.cores} available cores)`,
        formatBytes(env.memoryBytes),
        `Node.js ${env.runtimes.node}, Bun ${env.runtimes.bun}`,
    ]
}

export function publishedReport(
    comparison: ReleaseComparison,
    options: { repository: string; rawData: string; readme?: string },
): string {
    const { baseline, candidate, records, groups, mode } = comparison
    const sources = releaseLinks(comparison, options.repository)
    const projection = s13ReadmeProjection(comparison, options.repository)
    const published =
        mode === 'published'
            ? publishedReadmeReferences(options.repository)
            : undefined
    const archived = published
        ? undefined
        : archivedReadmeReference(
              comparison.runUrl,
              candidate.commit,
              options.repository,
          )
    const runner = archived
        ? undefined
        : publishedRunnerProjection(comparison, options.repository)
    const readmeLink = options.readme ?? '../README.md'
    const readmeContext = published
        ? `The README performance table retains the published results for ${published.versions} on Node.js ${published.nodeVersion}. [Performance table](${readmeLink}#performance) · ${published.link}`
        : archived
          ? `The [README performance table](${readmeLink}#performance) combines the v1.2.0 focus results from this report with the RentnerPDF, pdfmake and React-PDF results previously published on December 6. The comparison spans two runner sessions and Node.js versions. ${archived.links}`
          : comparison.referenceLibraries.length
            ? `The [README performance table](${readmeLink}#performance) includes ${referenceVersions(comparison.referenceLibraries)} for the four focus areas. Each reference used the same runner and Node.js version as the RentnerPDF releases for its scenario. The [raw results](${options.rawData}) include their measurements and unsupported workloads.${runner ? ' The README projects its figures onto the published v' + baseline.version + ' run, as the [README projection](#readme-projection) describes.' : ''}`
            : undefined
    const environments = groups.flatMap((group) => {
        const env = group.candidate.environment
        const ids = [
            ...new Set(
                group.candidate.records.map(({ scenario }) =>
                    scenario.toUpperCase(),
                ),
            ),
        ]
        const label = ids.join(', ')
        const old = group.baseline.environment
        if (published)
            return [
                [
                    `v${baseline.version}`,
                    label,
                    ...environmentDetails(old),
                    old.date.slice(0, 10),
                ],
                [
                    `v${candidate.version}`,
                    label,
                    ...environmentDetails(env),
                    env.date.slice(0, 10),
                ],
            ]
        return [
            [
                label,
                ...environmentDetails(env),
                old.date.slice(0, 10),
                env.date.slice(0, 10),
            ],
        ]
    })
    const sections = scenarioIds.flatMap((id) => {
        const pairs = records.filter((pair) => pair.baseline.scenario === id)
        if (pairs.length === 0) return []
        const scenario = isDocumentScenarioId(id)
            ? scenarios[id]
            : loadScenarios[id]
        const section = [
            `## ${id.toUpperCase()} – ${scenario.title}`,
            '',
            table(
                ['Runtime', 'Engine', ...columns(id)],
                pairs.flatMap(comparisonRows),
            ),
            '',
        ]
        if (id === 's8' || id === 's13') {
            section.push(
                ...coreWarnings(pairs, comparison),
                ...pairedRoundsSection(id, pairs),
            )
        }
        if (id === 's8') section.push(...eInvoiceTable(pairs))
        if (id === 's13' && projection) {
            section.push(
                '### S13 projection',
                '',
                projection.releaseMeasurements,
                '',
                `${projection.pairedMeasurements} [Paired S13 measurements](${options.repository}/actions/runs/${projection.pairedRun})`,
                '',
                `The README uses ${projection.estimatedThroughput.toLocaleString('en-US')} PDFs/s within the 3,033 to 3,078 PDFs/s range obtained by applying the two runners’ median throughput gains to the published v1.2.0 rate. It estimates p99 timer drift by multiplying the published v1.2.0 p99 by ${projection.timerDriftRatio.toFixed(4)}, the median of the 12 paired candidate-to-baseline p99 ratios. Both projections assume the relative effects carry over to the original AMD EPYC 9V74 runner.`,
                '',
            )
        }
        return section
    })
    const projectionSection = runner
        ? [
              '## README projection',
              '',
              `The README table keeps the published v${baseline.version} values. Each figure in a focus area is multiplied by the ratio between the published and the re-measured v${baseline.version} figure: the first factor scales throughput or time, the second peak RSS or server throughput. The same factors apply to v${candidate.version}, pdfmake and React-PDF, so the change between releases is the change measured on one runner. ${runner.note} ${runner.link}`,
              '',
              table(
                  [
                      'Focus area',
                      `Published v${baseline.version}`,
                      `Re-measured v${baseline.version}`,
                      'Factors',
                      `Projected v${candidate.version}`,
                  ],
                  focusAreas.map(([id, name]) => {
                      const pair = records.find(
                          (row) =>
                              row.baseline.scenario === id &&
                              row.baseline.library === 'rentnerpdf' &&
                              row.baseline.runtime === 'node',
                      )
                      if (!pair)
                          throw new Error(
                              `Missing README focus measurement for ${id}`,
                          )
                      const { factors, value } = runner.scale(id, pair.baseline)
                      return [
                          name,
                          value(pair.baseline).text,
                          focusValue(pair.baseline).text,
                          factors
                              .map((factor) => `×${factor.toFixed(3)}`)
                              .join(', '),
                          value(pairedCandidate(pair)).text,
                      ]
                  }),
              ),
              '',
          ]
        : []
    const viewer =
        comparison.runUrl && !archived
            ? publishedViewer(
                  candidate.commit,
                  comparison.runUrl,
                  options.repository,
                  comparison.baseline.commit,
              )
            : undefined
    const runId = comparison.runUrl?.split('/').at(-1) ?? '<run-id>'
    const method = published
        ? 'The baseline comes from the previous release’s published measurements. The candidate ran the corresponding workloads in a separate GitHub Actions run. Each release retains its own runner and benchmark harness.'
        : 'Both versions ran the same workload on the same machine within each group.'
    const reproduction = published
        ? 'The Benchmark report workflow reads the baseline measurements from the published release tag and measures the candidate. The benchmark-report artifact contains the report, its raw results and the updated README. Run these commands from the repository root to regenerate them. [Benchmark report workflow](../.github/workflows/benchmark-report.yml)'
        : 'The [Benchmark report workflow](../.github/workflows/benchmark-report.yml) builds both source revisions and measures each pair with the candidate’s benchmark harness. The `benchmark-report` artifact contains the report, its raw results and the updated README. To regenerate them from the paired measurement artifacts, run these commands from the repository root.'
    return [
        `# RentnerPDF v${candidate.version} vs v${baseline.version} benchmarks`,
        '',
        `Each measurement reads **v${baseline.version} → v${candidate.version}**. ${method} All required PDF correctness checks passed for the ${records.length} paired measurements. ${sources} · [Raw results](${options.rawData})`,
        '',
        ...(readmeContext ? [readmeContext, ''] : []),
        'Warm timings measure repeated renders in one process. When a scenario has no throughput batch, its rate is calculated from the warm median. Cold timings include starting a fresh process, loading the engine and rendering once. Peak RSS is the highest resident memory reported by the process. Timings on shared runners can vary between runs.',
        '',
        ...sections,
        ...(viewer ? [viewer.report, ''] : []),
        ...projectionSection,
        '## Measurement environments',
        '',
        table(
            [
                ...(published ? ['Release'] : []),
                'Scenarios',
                'Runner image or OS',
                'Architecture',
                'CPU',
                'RAM',
                'Runtimes',
                ...(published
                    ? ['Date (UTC)']
                    : [
                          `v${baseline.version} (UTC)`,
                          `v${candidate.version} (UTC)`,
                      ]),
            ],
            environments,
        ),
        '',
        '## Reproduce the report',
        '',
        reproduction,
        '',
        '```sh',
        `gh run download ${runId} --pattern 'benchmark-results-*' --dir benchmark-results`,
        'bun install --frozen-lockfile && bun run bench:install',
        ...(published
            ? [
                  `git show v${baseline.version}:docs/benchmark-results.json > published-benchmark-results.json`,
                  'bun run bench:publish benchmark-results/* --published-baseline published-benchmark-results.json --readme README.md',
              ]
            : ['bun run bench:publish benchmark-results/* --readme README.md']),
        '```',
        '',
    ].join('\n')
}
