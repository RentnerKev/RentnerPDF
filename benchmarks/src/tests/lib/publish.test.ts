import { describe, expect, test } from 'bun:test'
import { mkdtemp, mkdir, readFile, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { spawnSync } from 'node:child_process'
import manifest from '../../../package.json' with { type: 'json' }
import readmeReference from '../../../references/v1.2.0-readme.json' with { type: 'json' }
import v121Readme from '../../../references/v1.2.1-readme.json' with { type: 'json' }
import v130Readme from '../../../references/v1.3.0-readme.json' with { type: 'json' }
import v131Readme from '../../../references/v1.3.1-readme.json' with { type: 'json' }
import v132Readme from '../../../references/v1.3.2-readme.json' with { type: 'json' }
import v133Readme from '../../../references/v1.3.3-readme.json' with { type: 'json' }
import v140Readme from '../../../references/v1.4.0-readme.json' with { type: 'json' }
import viewer from '../../../references/viewer.json' with { type: 'json' }
import { referenceIds } from '../../lib/publish-focus.ts'
import { publishedReport } from '../../lib/publish.ts'
import {
    performanceSection,
    replacePerformance,
} from '../../lib/publish-readme.ts'
import {
    comparePublishedReleases,
    compareReleases,
    type Pair,
    releaseEngines,
    releaseRuntimes,
} from '../../lib/release-comparison.ts'
import { pairedScenarios, withRounds } from '../../lib/pair-rounds.ts'
import { latencySummary, summarize } from '../../lib/stats.ts'
import type {
    BenchmarkResults,
    PairRound,
    RunRecord,
} from '../../measure/Types/result.types.ts'
import type { ScenarioId } from '../../scenarios/Types/scenario.types.ts'

const repository = 'https://github.com/RentnerKev/RentnerPDF'
const options = {
    repository,
    rawData: 'results.json',
    report: 'docs/benchmarks.md',
}
const gate = {
    passed: true,
    checks: [
        {
            name: 'header',
            status: 'passed' as const,
            required: true,
            detail: 'PDF header',
        },
    ],
}

function measured(
    scenario: ScenarioId,
    library: RunRecord['library'],
    runtime: RunRecord['runtime'],
    time: number,
): RunRecord {
    const row = { scenario, library, runtime, gate }
    const latency = latencySummary([time])
    const rate = 1000 / time
    const rss = time * 1024 ** 2
    if (scenario === 's8')
        return {
            ...row,
            mass: [1_000, 10_000].map((documents) => ({
                workers: 4,
                parallelism: library === 'rentnerpdf' ? 'async' : 'workers',
                documents,
                wallMs: time,
                docsPerSecond: documents === 10_000 ? rate : 11,
                cpuMsPerDocument: time,
                maxRssBytes: rss,
                readyRssBytes: rss,
            })),
        }
    if (scenario === 's9')
        return {
            ...row,
            concurrency: [1, 4].map((level) => ({
                concurrency: level,
                documents: 400,
                wallMs: time,
                docsPerSecond: rate,
                latency,
                maxRssBytes: rss,
            })),
        }
    if (scenario === 's13')
        return {
            ...row,
            server: {
                server: runtime === 'bun' ? 'Bun.serve' : 'node:http',
                drift: latency,
                cpuMs: time,
                maxRssBytes: rss,
                concurrency: 8,
                durationMs: 1000,
                pdfs: rate,
                pdfsPerSecond: rate,
                invoiceLatency: latency,
                health: latency,
            },
        }
    return {
        ...row,
        warm: {
            setupMs: time,
            firstRenderMs: time,
            warm: summarize([time]),
            throughput: { documents: 100, docsPerSecond: rate },
            memory: {
                maxRssBytes: rss,
                heapUsedBytes: 1,
                externalBytes: 1,
                arrayBuffersBytes: 1,
            },
            outputBytes: 1024,
            gcBetweenSamples: true,
        },
    }
}

function input(scenarios: ScenarioId[], candidate: boolean): BenchmarkResults {
    const time = candidate ? 4 : 5
    const version = candidate ? '1.10.0' : '1.9.9'
    return {
        environment: {
            date: '2026-12-10T00:00:00Z',
            commit: (candidate ? 'b' : 'a').repeat(40),
            os: 'linux',
            arch: 'x64',
            cpu: 'test',
            cores: 4,
            memoryBytes: 16 * 1024 ** 3,
            runtimes: { bun: '1.4.5', node: '24.23.0' },
            quick: false,
            ci: {
                provider: 'github-actions',
                runUrl: `${repository}/actions/runs/123`,
            },
        },
        libraries: [...releaseEngines, 'pdfkit' as const].map((id) => ({
            id,
            packageName: id === 'pdfkit' ? 'pdfkit' : '@rentnerkev/pdf',
            version: `${version} (local build)`,
            installBytes: 1024,
            installPackages: 1,
        })),
        records: scenarios.flatMap((id) =>
            releaseRuntimes.flatMap((runtime) =>
                [...releaseEngines, 'pdfkit' as const].map((library) =>
                    measured(id, library, runtime, time),
                ),
            ),
        ),
    }
}

function pair(...ids: ScenarioId[]): Pair<BenchmarkResults> {
    return {
        baseline: input(ids, false),
        candidate: input(ids, true),
    }
}
function withReferences(...ids: ScenarioId[]) {
    const group = pair(...ids)
    const comparison: BenchmarkResults = {
        environment: group.candidate.environment,
        libraries: referenceIds.map((id) => {
            const packageName =
                id === 'pdfmake' ? 'pdfmake' : '@react-pdf/renderer'
            return {
                id,
                packageName,
                version: manifest.dependencies[packageName],
                installBytes: 512,
                installPackages: 3,
            }
        }),
        records: ids.flatMap((scenario) =>
            referenceIds.map((library): RunRecord =>
                scenario === 's12'
                    ? {
                          scenario,
                          library,
                          runtime: 'node',
                          unsupported: 'No running totals',
                      }
                    : measured(
                          scenario,
                          library,
                          'node',
                          library === 'pdfmake' ? 10 : 20,
                      ),
            ),
        ),
    }
    return { ...group, comparison }
}
/** The same result, measured from the published v1.2.1 commit. */
function fromV121(result: BenchmarkResults): BenchmarkResults {
    return {
        ...result,
        environment: {
            ...result.environment,
            commit: v121Readme.baselineCommit,
        },
    }
}
/** The same result, measured from the published v1.3.0 commit. */
function fromV130(result: BenchmarkResults): BenchmarkResults {
    return {
        ...result,
        environment: {
            ...result.environment,
            commit: v130Readme.baselineCommit,
        },
    }
}
/** The same result, measured from the v1.3.1 tag. */
function fromV131(result: BenchmarkResults): BenchmarkResults {
    return {
        ...result,
        environment: {
            ...result.environment,
            commit: v131Readme.baselineCommit,
        },
    }
}
/** The same result, measured from the v1.3.2 tag. */
function fromV132(result: BenchmarkResults): BenchmarkResults {
    return {
        ...result,
        environment: {
            ...result.environment,
            commit: v132Readme.baselineCommit,
        },
    }
}
/** The same result, measured from the v1.3.3 tag. */
function fromV133(result: BenchmarkResults): BenchmarkResults {
    return {
        ...result,
        environment: {
            ...result.environment,
            commit: v133Readme.baselineCommit,
        },
    }
}
/** The same result, measured from the v1.4.0 tag. */
function fromV140(result: BenchmarkResults): BenchmarkResults {
    return {
        ...result,
        environment: {
            ...result.environment,
            commit: v140Readme.baselineCommit,
        },
    }
}
/** Adds an e-invoice batch beside each S8 record's 1,000-invoice batch. */
function withEInvoices(
    result: BenchmarkResults,
    docsPerSecond: number,
    cpuMsPerDocument: number,
): BenchmarkResults {
    return {
        ...result,
        records: result.records.map((record) => {
            const [batch] = record.mass ?? []
            if (record.scenario !== 's8' || batch === undefined) return record
            return {
                ...record,
                mass: [
                    ...(record.mass ?? []),
                    {
                        ...batch,
                        docsPerSecond,
                        cpuMsPerDocument,
                        eInvoice: true,
                    },
                ],
            }
        }),
    }
}
/** Speeds of the baseline in four rounds; another process slows the first. */
const roundSpeeds = [100, 200, 210, 190]
interface RoundOptions {
    readonly candidate: boolean
    /** The candidate's speed over the baseline's in a round. */
    readonly change: (round: number) => number
    readonly cpuMsPerPdf: number
}
/** The rounds of a native S8 or S13 record. */
function roundsOf(
    { mass, server }: RunRecord,
    { candidate, change, cpuMsPerPdf }: RoundOptions,
): PairRound[] {
    return roundSpeeds.map((speed, index) => {
        const rate = candidate ? speed * change(index) : speed
        const first = (index % 2 === 0) !== candidate
        const batch = mass?.find(({ documents }) => documents === 10_000)
        if (batch)
            return {
                first,
                mass: {
                    ...batch,
                    docsPerSecond: rate,
                    wallMs: (10_000 / rate) * 1000,
                    cpuMsPerDocument: cpuMsPerPdf,
                },
            }
        return {
            first,
            server: {
                ...server!,
                pdfs: rate,
                pdfsPerSecond: rate,
                cpuMs: cpuMsPerPdf * rate,
                drift: latencySummary([1000 / rate]),
            },
        }
    })
}
function addRounds(
    result: BenchmarkResults,
    round: RoundOptions,
): BenchmarkResults {
    return pairedScenarios.reduce(
        (merged, id) =>
            withRounds(
                merged,
                id,
                new Map(
                    merged.records
                        .filter(
                            ({ scenario, library }) =>
                                scenario === id && library === 'rentnerpdf',
                        )
                        .map((record) => [
                            record.runtime,
                            roundsOf(record, round),
                        ]),
                ),
            ),
        result,
    )
}
/** The four focus areas, with rounds for S8 and S13. */
function inRounds(change: RoundOptions['change'], cpuMsPerPdf = 5) {
    const group = withReferences('s8', 's12', 's3', 's13')
    return {
        ...group,
        baseline: addRounds(group.baseline, {
            candidate: false,
            change,
            cpuMsPerPdf: 5,
        }),
        candidate: addRounds(group.candidate, {
            candidate: true,
            change,
            cpuMsPerPdf,
        }),
    }
}
function roundsReport(...rounds: Parameters<typeof inRounds>) {
    return publishedReport(compareReleases([inRounds(...rounds)]), options)
}
/** The server's timers had no drift in any round. */
function withoutDrift(result: BenchmarkResults): BenchmarkResults {
    return {
        ...result,
        records: result.records.map((record) =>
            record.server && record.rounds
                ? {
                      ...record,
                      server: {
                          ...record.server,
                          drift: latencySummary([0]),
                      },
                      rounds: record.rounds.map((round) => ({
                          ...round,
                          server: {
                              ...round.server!,
                              drift: latencySummary([0]),
                          },
                      })),
                  }
                : record,
        ),
    }
}
/** A result with rounds from a run of its own. */
function separateRun(result: BenchmarkResults, id: number): BenchmarkResults {
    return {
        ...result,
        environment: {
            ...result.environment,
            ci: {
                provider: 'github-actions',
                runUrl: `${repository}/actions/runs/${id}`,
            },
        },
        // Each run paired its candidate with a release of its own.
        records: result.records.map((record) =>
            record.rounds
                ? {
                      ...record,
                      rounds: record.rounds.map((round, index) => ({
                          ...round,
                          first: index % 2 === 1,
                      })),
                  }
                : record,
        ),
    }
}
function onlyNode(result: BenchmarkResults): BenchmarkResults {
    return {
        ...result,
        records: result.records.filter((row) => row.runtime === 'node'),
    }
}

describe('release benchmark publication', () => {
    test('uses the published README snapshot only for the selected candidate run', () => {
        const paired = compareReleases([pair('s8', 's13', 's12', 's3')])
        const selected = {
            ...paired,
            runUrl: `${repository}/actions/runs/${readmeReference.candidateRun}`,
            candidate: {
                version: '1.2.0',
                commit: readmeReference.candidateCommit,
            },
        }
        const readme = performanceSection(selected, options)
        expect(readme).toContain('RentnerPDF (previous README)')
        expect(readme).toContain('RentnerPDF v1.2.0')
        expect(readme).toContain('Change across runs')
        expect(readme).toContain('1,212 docs/s, 187 MiB')
        expect(readme).toContain('89 docs/s, 1.30 GiB')
        expect(readme).toContain('74 docs/s, 7.37 GiB')
        expect(readme).toContain('87.5 ms, 192 MiB')
        expect(readme).toContain('3.02 s, 1.85 GiB')
        expect(readme).toContain(
            `${repository}/actions/runs/${readmeReference.previousRun}`,
        )
        expect(readme).toContain('Node.js 24.22.3')
        expect(readme).toContain('Node.js 24.23.0')
        expect(publishedReport(selected, options)).toContain(
            'two runner sessions and Node.js versions',
        )
        expect(() => performanceSection(paired, options)).toThrow(
            'Missing README reference measurement',
        )
    })

    test('pairs by workload and ref, includes load curves and keeps only the two measured engines', () => {
        const first = pair('s3')
        const loads = pair('s8', 's9', 's13')
        const comparison = compareReleases([
            loads,
            {
                ...first,
                candidate: {
                    ...first.candidate,
                    records: first.candidate.records.toReversed(),
                },
            },
        ])
        expect(comparison.groups[0]?.baseline.records[0]?.scenario).toBe('s3')
        expect(comparison.records).toHaveLength(16)
        const report = publishedReport(comparison, options)
        expect(report).toContain('# RentnerPDF v1.10.0 vs v1.9.9 benchmarks')
        expect(report).toContain('| Node.js | Native | 5.00 ms → 4.00 ms')
        expect(report).toContain(
            '| Bun | WASM | 10,000 | 4 | Workers | 200.0 → 250.0',
        )
        expect(report).toContain('| Node.js | Native | 4 | 400 |')
        expect(report).toContain(`${repository}/commit/${'a'.repeat(40)}`)
        expect(report).toContain(`${repository}/commit/${'b'.repeat(40)}`)
        expect(report).toContain('gh run download 123')
        expect(report).not.toContain('pdfkit')
        expect(JSON.stringify(comparison.groups)).not.toContain('pdfkit')
    })

    test('rejects duplicate or unmatched records, even across input groups', () => {
        const group = pair('s3')
        const candidate = group.candidate
        expect(() => compareReleases([group, group])).toThrow(
            'Duplicate benchmark record across groups',
        )
        expect(() =>
            compareReleases([
                {
                    ...group,
                    candidate: {
                        ...candidate,
                        records: [...candidate.records, ...candidate.records],
                    },
                },
            ]),
        ).toThrow('Duplicate benchmark record in candidate')
        expect(() =>
            compareReleases([
                {
                    ...group,
                    candidate: {
                        ...candidate,
                        records: candidate.records.slice(1),
                    },
                },
            ]),
        ).toThrow('Missing candidate benchmark record')
        expect(() =>
            compareReleases([
                {
                    baseline: onlyNode(group.baseline),
                    candidate: onlyNode(candidate),
                },
            ]),
        ).toThrow('Missing release benchmark record')
    })

    test('rejects unmatched releases, machines, quick runs, and failed or skipped required checks', () => {
        const group = pair('s3')
        const other = pair('s12')
        const candidate = group.candidate
        const env = candidate.environment
        expect(() =>
            compareReleases([
                { baseline: candidate, candidate: group.baseline },
            ]),
        ).toThrow('newer release')
        expect(() =>
            compareReleases([
                {
                    ...group,
                    candidate: {
                        ...candidate,
                        environment: { ...env, quick: true },
                    },
                },
            ]),
        ).toThrow('full measurements')
        expect(() =>
            compareReleases([
                {
                    ...group,
                    candidate: {
                        ...candidate,
                        environment: { ...env, cpu: 'other' },
                    },
                },
            ]),
        ).toThrow('same runner')
        expect(() =>
            compareReleases([
                group,
                {
                    ...other,
                    candidate: {
                        ...other.candidate,
                        environment: { ...env, commit: 'c'.repeat(40) },
                    },
                },
            ]),
        ).toThrow('same two releases')
        expect(() =>
            compareReleases([
                {
                    ...group,
                    candidate: {
                        ...candidate,
                        libraries: candidate.libraries.map((lib) =>
                            lib.id === 'rentnerpdf'
                                ? { ...lib, version: '2.0.0' }
                                : lib,
                        ),
                    },
                },
            ]),
        ).toThrow('one RentnerPDF version')
        for (const failed of [
            undefined,
            { ...gate, passed: false },
            {
                ...gate,
                checks: [
                    {
                        name: 'qpdf',
                        required: true,
                        status: 'skipped' as const,
                        detail: 'missing',
                    },
                ],
            },
        ]) {
            const [row, ...remaining] = candidate.records
            if (!row) throw new Error('Missing fixture')
            expect(() =>
                compareReleases([
                    {
                        ...group,
                        candidate: {
                            ...candidate,
                            records: [{ ...row, gate: failed }, ...remaining],
                        },
                    },
                ]),
            ).toThrow('correctness checks')
        }
    })

    test('rejects missing or duplicate batch dimensions', () => {
        const group = pair('s8')
        for (const modify of [
            (r: RunRecord) => r.mass?.slice(0, 1),
            (r: RunRecord) => [...(r.mass ?? []), ...(r.mass ?? [])],
        ]) {
            const candidate = {
                ...group.candidate,
                records: group.candidate.records.map((r) => ({
                    ...r,
                    mass: modify(r),
                })),
            }
            expect(() =>
                publishedReport(
                    compareReleases([{ ...group, candidate }]),
                    options,
                ),
            ).toThrow('workload in s8')
        }
    })

    test('reports the e-invoice batches beside the plain ones of the same run', () => {
        const group = withReferences('s8', 's12', 's3', 's13')
        const comparison = compareReleases([
            {
                ...group,
                baseline: withEInvoices(group.baseline, 10, 6),
                candidate: withEInvoices(group.candidate, 8, 6),
            },
        ])
        const report = publishedReport(comparison, options)
        const [plain, eInvoice] = report
            .split('## S9')[0]
            ?.split('### S8 e-invoices') ?? ['', '']
        expect(plain).toContain(
            '| Node.js | Native | 1,000 | 4 | Async | 11.0 → 11.0 | 5.00 ms → 4.00 ms |',
        )
        expect(eInvoice).toContain(
            '| Runtime | Engine | Invoices | Parallel renders | Mode | Docs/s | Docs/s vs plain | CPU per invoice | Extra CPU per invoice | Peak RSS |',
        )
        expect(eInvoice).toContain(
            '| Node.js | Native | 1,000 | 4 | Async | 10.0 → 8.00 | 0.91× → 0.73× | 6.00 ms → 6.00 ms | +1.00 ms (+20 %) → +2.00 ms (+50 %) | 5.0 MiB → 4.0 MiB |',
        )
        expect(eInvoice).toContain('| Bun | WASM | 1,000 | 4 | Workers |')
        // The README keeps the plain 10,000-invoice batch as its focus.
        expect(performanceSection(comparison, options)).toContain(
            '| 10,000 invoices, 4 concurrent renders | 200.0 docs/s, 5.0 MiB | 250.0 docs/s, 4.0 MiB |',
        )
        expect(
            publishedReport(compareReleases([group]), options),
        ).not.toContain('e-invoice')
        expect(() =>
            publishedReport(
                compareReleases([
                    {
                        ...group,
                        baseline: withEInvoices(group.baseline, 10, 6),
                    },
                ]),
                options,
            ),
        ).toThrow('Missing candidate e-invoice workload in s8')
    })

    test('uses the four native Node.js workloads and the 10,000-invoice four-in-flight measurement', () => {
        const comparison = compareReleases([
            withReferences('s8', 's12', 's3', 's13'),
        ])
        const section = performanceSection(comparison, options)
        expect(section).toContain(
            '| Focus area | RentnerPDF v1.9.9 | RentnerPDF v1.10.0 | Change | pdfmake | React-PDF |',
        )
        expect(section).toContain(
            `pdfmake ${manifest.dependencies.pdfmake} and React-PDF ${manifest.dependencies['@react-pdf/renderer']}`,
        )
        expect(section).toContain(
            '| 10,000 invoices, 4 concurrent renders | 200.0 docs/s, 5.0 MiB | 250.0 docs/s, 4.0 MiB | +25.0% | 100.0 docs/s, 10.0 MiB | 50.0 docs/s, 20.0 MiB |',
        )
        expect(section).toContain(
            '5.00 ms at 200.0 PDFs/s | 4.00 ms at 250.0 PDFs/s | -20.0% | 10.0 ms at 100.0 PDFs/s | 20.0 ms at 50.0 PDFs/s',
        )
        expect(section).toContain(
            '100-page text report | 5.00 ms, 5.0 MiB | 4.00 ms, 4.0 MiB | -20.0% | 10.0 ms, 10.0 MiB | 20.0 ms, 20.0 MiB',
        )
        expect(section).toContain(
            '500-page statement, 24,000 rows with running totals | 5.00 ms, 5.0 MiB | 4.00 ms, 4.0 MiB | -20.0% | Not supported | Not supported',
        )
        expect(() =>
            performanceSection(compareReleases([pair('s3')]), options),
        ).toThrow('Missing README focus')
    })

    test('publishes the median change of the rounds instead of one measurement', () => {
        // The last round of the candidate has a lucky machine.
        const comparison = compareReleases([
            inRounds((round) => (round === 3 ? 1.5 : 1.1)),
        ])
        const section = performanceSection(comparison, options)
        expect(section).toContain(
            '| 10,000 invoices, 4 concurrent renders | 195.0 docs/s, 5.0 MiB | 214.5 docs/s, 4.0 MiB | +10.0% |',
        )
        expect(section).toContain(
            '| HTTP invoice server, timer drift p99 | 5.13 ms at 195.0 PDFs/s | 4.67 ms at 214.5 PDFs/s | -9.1% |',
        )
        const report = publishedReport(comparison, options)
        expect(report).toContain('### S8 rounds')
        expect(report).toContain('### S13 rounds')
        expect(report).toContain('on the native engine 4 times in turns')
        expect(report).toContain(
            '| Node.js | Docs/s | 195.0 → 225.5 | +10.0% | +10.0% to +50.0% |',
        )
        expect(report).toContain(
            '| Bun | CPU per PDF | 5.00 ms → 5.00 ms | 0.0% | 0.0% to 0.0% |',
        )
        // The raw data keeps every round for the release notes check.
        expect(
            comparison.groups[0]?.candidate.records.find(
                ({ rounds }) => rounds !== undefined,
            )?.rounds,
        ).toHaveLength(4)
    })

    test('warns when only the CPU cores in use explain a change', () => {
        const warned = roundsReport(() => 1.1)
        expect(warned).toContain('> [!WARNING]')
        expect(warned).toContain(
            '> - Node.js, Native: 0.97 CPU cores for v1.9.9, 1.07 for v1.10.0',
        )
        // Less CPU time per PDF is a gain of the release itself.
        expect(roundsReport(() => 1.1, 4.5)).not.toContain('[!WARNING]')
        expect(roundsReport(() => 1.02)).not.toContain('[!WARNING]')
    })

    test('rejects rounds that do not belong together', () => {
        const group = inRounds(() => 1.1)
        function changed(
            edit: (rounds: readonly PairRound[]) => readonly PairRound[],
        ) {
            return {
                ...group,
                candidate: {
                    ...group.candidate,
                    records: group.candidate.records.map((record) =>
                        record.rounds
                            ? Object.assign({}, record, {
                                  rounds: edit(record.rounds),
                              })
                            : record,
                    ),
                },
            }
        }
        expect(() =>
            compareReleases([changed((rounds) => rounds.slice(1))]),
        ).toThrow('different number of rounds')
        // Both releases cannot run first in the same round.
        expect(() =>
            compareReleases([
                changed((rounds) =>
                    rounds.map((round) => ({ ...round, first: !round.first })),
                ),
            ]),
        ).toThrow('Invalid round 1')
        expect(() =>
            compareReleases([
                changed((rounds) => rounds.map(({ first }) => ({ first }))),
            ]),
        ).toThrow('Invalid round 1')
    })

    test('keeps the measured timer drift when the baseline has none', () => {
        const group = inRounds(() => 1.1)
        const comparison = compareReleases([
            {
                ...group,
                baseline: withoutDrift(group.baseline),
                candidate: withoutDrift(group.candidate),
            },
        ])
        expect(performanceSection(comparison, options)).toContain(
            '| HTTP invoice server, timer drift p99 | 0.00 ms at 195.0 PDFs/s | 0.00 ms at 214.5 PDFs/s | – |',
        )
        const report = publishedReport(comparison, options)
        expect(report).toContain(
            '| Node.js | Timer drift p99 | 0.00 ms → 0.00 ms | – | – |',
        )
        expect(report).not.toContain('NaN')
    })

    test('does not pair the rounds of separate published runs', () => {
        const group = compareReleases([inRounds(() => 1.1)]).groups[0]
        if (!group) throw new Error('Missing archived measurements')
        const next = separateRun(group.candidate, 456)
        const comparison = comparePublishedReleases(
            [{ candidate: separateRun(group.baseline, 455) }],
            [next],
        )
        const report = publishedReport(comparison, options)
        expect(report).not.toContain('### S8 rounds')
        expect(report).not.toContain('### S13 rounds')
        expect(report).toContain('| Node.js | Native |')
        expect(comparison.groups[0]?.candidate).toEqual(next)
        expect(
            comparison.records.some(({ candidate: row }) => row.rounds),
        ).toBe(false)
    })

    test('projects paired v1.2.1 comparisons onto the published v1.2.1 run', () => {
        const group = withReferences('s8', 's12', 's3', 's13')
        const comparison = compareReleases([
            { ...group, baseline: fromV121(group.baseline) },
        ])
        const section = performanceSection(comparison, options)
        // v1.2.1 keeps its published values; every other figure in a row
        // uses the same factors, so the change stays the paired change.
        expect(section).toContain(
            '| 10,000 invoices, 4 concurrent renders | 1620.8 docs/s, 129.6 MiB | 2026.1 docs/s, 103.6 MiB | +25.0% | 810.4 docs/s, 259.1 MiB | 405.2 docs/s, 518.2 MiB |',
        )
        expect(section).toContain(
            '| HTTP invoice server, timer drift p99 | 1.58 ms at 3050.0 PDFs/s | 1.27 ms at 3812.5 PDFs/s | -20.0% | 3.16 ms at 1525.0 PDFs/s | 6.33 ms at 762.5 PDFs/s |',
        )
        expect(section).toContain(
            '| 500-page statement, 24,000 rows with running totals | 323.7 ms, 327.1 MiB | 259.0 ms, 261.6 MiB | -20.0% | Not supported | Not supported |',
        )
        // The table follows the heading directly; the report explains it.
        expect(section).toStartWith('## Performance\n\n| Focus area |')
        const report = publishedReport(comparison, options)
        expect(report).toContain('## README projection')
        expect(report).toContain(
            `${repository}/blob/${v121Readme.baselineCommit}/README.md#performance`,
        )
        expect(report).toContain(
            '| 100-page text report | 36.5 ms, 176.6 MiB | 5.00 ms, 5.0 MiB | ×7.309, ×35.313 | 29.2 ms, 141.3 MiB |',
        )
        expect(report).toContain(
            'The published v1.2.1 HTTP values were themselves projected for the v1.2.0 runner.',
        )
        // Another baseline keeps the measured values and their description.
        const unprojected = performanceSection(
            compareReleases([group]),
            options,
        )
        expect(unprojected).toContain('use the same runner and Node.js version')
        expect(unprojected).toContain('200.0 docs/s, 5.0 MiB | 250.0 docs/s')
    })

    test('projects paired v1.3.0 comparisons onto the published v1.3.0 run', () => {
        const group = withReferences('s8', 's12', 's3', 's13')
        const comparison = compareReleases([
            { ...group, baseline: fromV130(group.baseline) },
        ])
        const section = performanceSection(comparison, options)
        expect(section).toContain(
            '| 10,000 invoices, 4 concurrent renders | 1822.4 docs/s, 125.6 MiB | 2278.1 docs/s, 100.5 MiB | +25.0% | 911.2 docs/s, 251.3 MiB | 455.6 docs/s, 502.6 MiB |',
        )
        expect(section).toContain(
            '| HTTP invoice server, timer drift p99 | 1.30 ms at 3460.5 PDFs/s | 1.04 ms at 4325.7 PDFs/s | -20.0% | 2.61 ms at 1730.3 PDFs/s | 5.22 ms at 865.1 PDFs/s |',
        )
        expect(section).toContain(
            '| 500-page statement, 24,000 rows with running totals | 266.1 ms, 304.2 MiB | 212.9 ms, 243.3 MiB | -20.0% | Not supported | Not supported |',
        )
        expect(section).toStartWith('## Performance\n\n| Focus area |')
        const report = publishedReport(comparison, options)
        expect(report).toContain(
            `${repository}/blob/${v130Readme.baselineCommit}/README.md#performance`,
        )
        expect(report).toContain(
            '| 100-page text report | 29.9 ms, 178.6 MiB | 5.00 ms, 5.0 MiB | ×5.984, ×35.723 | 23.9 ms, 142.9 MiB |',
        )
        expect(report).toContain(
            'The published v1.3.0 values were themselves projected onto the published v1.2.1 run.',
        )
    })

    test('projects paired v1.3.1 comparisons onto the published v1.3.1 run', () => {
        const group = withReferences('s8', 's12', 's3', 's13')
        const comparison = compareReleases([
            { ...group, baseline: fromV131(group.baseline) },
        ])
        const section = performanceSection(comparison, options)
        expect(section).toContain(
            '| 10,000 invoices, 4 concurrent renders | 1871.1 docs/s, 123.9 MiB | 2338.8 docs/s, 99.1 MiB | +25.0% | 935.5 docs/s, 247.8 MiB | 467.8 docs/s, 495.5 MiB |',
        )
        expect(section).toContain(
            '| HTTP invoice server, timer drift p99 | 1.08 ms at 3735.0 PDFs/s | 0.86 ms at 4668.7 PDFs/s | -20.0% | 2.15 ms at 1867.5 PDFs/s | 4.31 ms at 933.7 PDFs/s |',
        )
        expect(section).toContain(
            '| 500-page statement, 24,000 rows with running totals | 254.5 ms, 310.0 MiB | 203.6 ms, 248.0 MiB | -20.0% | Not supported | Not supported |',
        )
        const report = publishedReport(comparison, options)
        // The tag's README shows the unprojected run, so the link names the
        // README that published the projected values.
        expect(report).toContain(
            `results](${repository}/blob/${v131Readme.readmeCommit}/README.md#performance)`,
        )
        expect(report).not.toContain(
            `${repository}/blob/${v131Readme.baselineCommit}/README.md`,
        )
        expect(report).toContain(
            '| 100-page text report | 29.8 ms, 182.0 MiB | 5.00 ms, 5.0 MiB | ×5.968, ×36.403 | 23.9 ms, 145.6 MiB |',
        )
        expect(report).toContain(v131Readme.note)
    })

    test('projects paired v1.3.2 comparisons onto the published v1.3.2 run', () => {
        const group = withReferences('s8', 's12', 's3', 's13')
        const comparison = compareReleases([
            { ...group, baseline: fromV132(group.baseline) },
        ])
        const section = performanceSection(comparison, options)
        expect(section).toContain(
            '| 10,000 invoices, 4 concurrent renders | 1863.3 docs/s, 126.2 MiB | 2329.1 docs/s, 101.0 MiB | +25.0% | 931.6 docs/s, 252.4 MiB | 465.8 docs/s, 504.9 MiB |',
        )
        expect(section).toContain(
            '| HTTP invoice server, timer drift p99 | 0.91 ms at 3895.1 PDFs/s | 0.73 ms at 4868.8 PDFs/s | -20.0% | 1.82 ms at 1947.5 PDFs/s | 3.63 ms at 973.8 PDFs/s |',
        )
        expect(section).toContain(
            '| 500-page statement, 24,000 rows with running totals | 252.1 ms, 325.7 MiB | 201.7 ms, 260.5 MiB | -20.0% | Not supported | Not supported |',
        )
        const report = publishedReport(comparison, options)
        expect(report).toContain(
            `${repository}/blob/${v132Readme.baselineCommit}/README.md#performance`,
        )
        expect(report).toContain(
            '| 100-page text report | 30.3 ms, 180.0 MiB | 5.00 ms, 5.0 MiB | ×6.051, ×35.993 | 24.2 ms, 144.0 MiB |',
        )
        expect(report).toContain(v132Readme.note)
    })

    test('projects paired v1.3.3 comparisons onto the published v1.3.3 run', () => {
        const group = withReferences('s8', 's12', 's3', 's13')
        const comparison = compareReleases([
            { ...group, baseline: fromV133(group.baseline) },
        ])
        const section = performanceSection(comparison, options)
        expect(section).toContain(
            '| 10,000 invoices, 4 concurrent renders | 1846.5 docs/s, 126.4 MiB | 2308.2 docs/s, 101.2 MiB | +25.0% | 923.3 docs/s, 252.9 MiB | 461.6 docs/s, 505.8 MiB |',
        )
        expect(section).toContain(
            '| HTTP invoice server, timer drift p99 | 0.93 ms at 3839.4 PDFs/s | 0.75 ms at 4799.2 PDFs/s | -20.0% | 1.86 ms at 1919.7 PDFs/s | 3.73 ms at 959.8 PDFs/s |',
        )
        expect(section).toContain(
            '| 500-page statement, 24,000 rows with running totals | 250.0 ms, 315.5 MiB | 200.0 ms, 252.4 MiB | -20.0% | Not supported | Not supported |',
        )
        const report = publishedReport(comparison, options)
        expect(report).toContain(
            `${repository}/blob/${v133Readme.baselineCommit}/README.md#performance`,
        )
        expect(report).toContain(
            '| 100-page text report | 30.7 ms, 185.3 MiB | 5.00 ms, 5.0 MiB | ×6.146, ×37.057 | 24.6 ms, 148.2 MiB |',
        )
        expect(report).toContain(v133Readme.note)
    })

    test('projects paired v1.4.0 comparisons onto the published v1.4.0 run', () => {
        const group = withReferences('s8', 's12', 's3', 's13')
        const comparison = compareReleases([
            { ...group, baseline: fromV140(group.baseline) },
        ])
        const section = performanceSection(comparison, options)
        expect(section).toContain(
            '| 10,000 invoices, 4 concurrent renders | 1858.2 docs/s, 127.4 MiB | 2322.8 docs/s, 101.9 MiB | +25.0% | 929.1 docs/s, 254.8 MiB | 464.6 docs/s, 509.5 MiB |',
        )
        expect(section).toContain(
            '| HTTP invoice server, timer drift p99 | 0.93 ms at 3861.5 PDFs/s | 0.74 ms at 4826.9 PDFs/s | -20.0% | 1.85 ms at 1930.8 PDFs/s | 3.71 ms at 965.4 PDFs/s |',
        )
        expect(section).toContain(
            '| 500-page statement, 24,000 rows with running totals | 248.6 ms, 318.2 MiB | 198.9 ms, 254.6 MiB | -20.0% | Not supported | Not supported |',
        )
        const report = publishedReport(comparison, options)
        expect(report).toContain(
            `${repository}/blob/${v140Readme.baselineCommit}/README.md#performance`,
        )
        expect(report).toContain(
            '| 100-page text report | 31.4 ms, 184.2 MiB | 5.00 ms, 5.0 MiB | ×6.271, ×36.836 | 25.1 ms, 147.3 MiB |',
        )
        expect(report).toContain(v140Readme.note)
    })

    test('shows three documents of the viewers in the README and every table in the report', () => {
        const paired = compareReleases([
            withReferences('s8', 's12', 's3', 's13'),
        ])
        const comparison = {
            ...paired,
            candidate: { ...paired.candidate, commit: viewer.commit },
            runUrl: `${repository}/actions/runs/${viewer.run}`,
        }
        const report = publishedReport(comparison, options)
        expect(report).toContain('\n## PDF viewers\n')
        expect(report).toContain('| 1-page invoice, 10 Mbit/s |')
        expect(report).toContain('| Drawing a page')
        const section = performanceSection(comparison, options)
        expect(section).toContain(
            '[Viewer results](docs/benchmarks.md#pdf-viewers)',
        )
        expect(section).toContain('\n### PDF viewers\n')
        expect(section).toContain('| 500-page statement |')
        expect(section).not.toContain('10 Mbit/s')
        expect(section).not.toContain('Drawing a page')
        // Samples of another run are not published.
        expect(publishedReport(paired, options)).not.toContain('PDF viewers')
        expect(performanceSection(paired, options)).not.toContain('viewers')
    })

    test('requires reference versions, runner, candidate commit, complete Node.js rows and valid gates', () => {
        const group = withReferences('s3', 's12')
        const refs = group.comparison
        const [row, ...others] = refs.records
        const [library, ...libraries] = refs.libraries
        if (!row || !library) throw new Error('Missing reference fixture')
        function rejected(comparison: BenchmarkResults, message: string) {
            return expect(() =>
                compareReleases([{ ...group, comparison }]),
            ).toThrow(message)
        }
        rejected(
            {
                ...refs,
                environment: { ...refs.environment, commit: 'c'.repeat(40) },
            },
            'candidate commit',
        )
        rejected(
            {
                ...refs,
                environment: { ...refs.environment, cpu: 'another runner' },
            },
            'runner',
        )
        rejected(
            {
                ...refs,
                libraries: [{ ...library, version: '0.0.1' }, ...libraries],
            },
            'benchmark manifest version',
        )
        rejected({ ...refs, records: others }, 'Missing reference record')
        rejected(
            { ...refs, records: [...refs.records, row] },
            'duplicate reference record',
        )
        rejected(
            { ...refs, records: [{ ...row, runtime: 'bun' }, ...others] },
            'Unexpected',
        )
        rejected(
            {
                ...refs,
                records: [{ ...row, unsupported: 'failed' }, ...others],
            },
            'correctness checks',
        )
        const invalid = { ...row, gate: { ...gate, passed: false } }
        rejected(
            { ...refs, records: [invalid, ...others] },
            'correctness checks',
        )
        rejected(
            {
                ...refs,
                records: refs.records.map((r) =>
                    r.scenario === 's12'
                        ? Object.assign({}, r, { error: 'failed' })
                        : r,
                ),
            },
            'correctness checks',
        )
        expect(() =>
            performanceSection(
                compareReleases([pair('s8', 's12', 's3', 's13')]),
                options,
            ),
        ).toThrow('Missing README reference')
    })

    test('keeps fenced headings, surrounding bytes and the original README line endings', () => {
        const prefix = '# Example\r\n\r\n```md\r\n## Performance\r\n```\r\n\r\n'
        const suffix = '## Usage\r\n\r\n  custom spacing  \r\n'
        const content =
            prefix +
            '## Performance\r\nold\r\n```md\r\n## Example\r\n```\r\n\r\n' +
            suffix
        expect(replacePerformance(content, '## Performance\n\nnew')).toBe(
            prefix + '## Performance\r\n\r\nnew\r\n\r\n' + suffix,
        )
        expect(() => replacePerformance(prefix + suffix, '')).toThrow(
            'exactly one',
        )
        expect(() =>
            replacePerformance(content + '## Performance\n', ''),
        ).toThrow('exactly one')
    })

    test('writes paired raw JSON, a Markdown report and only the README section through the public command', async () => {
        const directory = await mkdtemp(
            join(tmpdir(), 'rentnerpdf-release-bench-'),
        )
        try {
            const group = withReferences('s3', 's8', 's12', 's13')
            const inputDirectory = join(directory, 'release-pair')
            await mkdir(inputDirectory)
            const readme = join(directory, 'README.md')
            const out = join(directory, 'release.md')
            const raw = join(directory, 'release.json')
            const prefix = '# Product\r\n\r\nKeep   this  spacing.\r\n\r\n'
            const suffix = '## Usage\r\n\r\nKeep this end.  \r\n'
            await Promise.all([
                writeFile(
                    join(inputDirectory, 'baseline.json'),
                    JSON.stringify(group.baseline),
                ),
                writeFile(
                    join(inputDirectory, 'candidate.json'),
                    JSON.stringify(group.candidate),
                ),
                writeFile(
                    join(inputDirectory, 'comparison.json'),
                    JSON.stringify(group.comparison),
                ),
                writeFile(
                    readme,
                    prefix + '## Performance\r\nold\r\n\r\n' + suffix,
                ),
            ])
            const result = spawnSync(
                process.execPath,
                [
                    '--no-env-file',
                    'run',
                    'bench:publish',
                    inputDirectory,
                    '--out',
                    out,
                    '--raw',
                    raw,
                    '--readme',
                    readme,
                ],
                {
                    cwd: fileURLToPath(
                        new URL('../../../../', import.meta.url),
                    ),
                    encoding: 'utf8',
                },
            )
            expect(result.stderr + result.stdout).toContain('Wrote ')
            expect(result.status).toBe(0)
            expect(await readFile(out, 'utf8')).toContain(
                '[Raw results](release.json)',
            )
            const json = await readFile(raw, 'utf8')
            expect(json).not.toContain('pdfkit')
            expect(JSON.parse(json)).toEqual(compareReleases([group]).groups)
            const updated = await readFile(readme, 'utf8')
            expect(updated.startsWith(prefix)).toBe(true)
            expect(updated.endsWith(suffix)).toBe(true)
            expect(updated).toContain('](release.md)')
        } finally {
            await rm(directory, { recursive: true, force: true })
        }
    })

    test('publishes the archived RentnerPDF baseline and keeps the reference cells across candidate runs', () => {
        const paired = compareReleases([
            withReferences('s3', 's8', 's12', 's13'),
        ])
        const group = paired.groups[0]
        if (!group) throw new Error('Missing archived measurements')
        const archive = [{ ...group, candidate: group.baseline }]
        const candidate: BenchmarkResults = {
            ...group.candidate,
            environment: {
                ...group.candidate.environment,
                cpu: 'another runner',
                ci: {
                    provider: 'github-actions',
                    runUrl: `${repository}/actions/runs/456`,
                },
            },
        }
        const comparison = comparePublishedReleases(archive, [candidate])
        expect(comparison.groups[0]?.baseline).toEqual(group.baseline)
        const section = performanceSection(comparison, options)
        expect(section).toContain(
            '| 10,000 invoices, 4 concurrent renders | 200.0 docs/s, 5.0 MiB | 250.0 docs/s, 4.0 MiB | +25.0% | 89 docs/s, 1.30 GiB | 74 docs/s, 7.37 GiB |',
        )
        expect(section).not.toContain('The RentnerPDF columns summarize')
        expect(section).toContain('Change across runs')
        expect(section).not.toContain('3050.0 PDFs/s')
        const report = publishedReport(comparison, options)
        expect(report).toContain('a separate GitHub Actions run')
        expect(report).toContain('another runner')
        expect(report).toContain('--published-baseline')

        const earlier = {
            ...group.baseline,
            environment: {
                ...group.baseline.environment,
                commit: 'c'.repeat(40),
                ci: {
                    provider: 'github-actions' as const,
                    runUrl: `${repository}/actions/runs/99`,
                },
            },
            libraries: group.baseline.libraries.map((library) => ({
                ...library,
                version: '1.9.8 (local build)',
            })),
            records: group.baseline.records.map((row) =>
                measured(row.scenario, row.library, row.runtime, 8),
            ),
        }
        const withHistory = comparePublishedReleases(
            [{ baseline: earlier, candidate: group.baseline }],
            [candidate],
        )
        const history = performanceSection(withHistory, options)
        expect(history).toContain(
            'RentnerPDF v1.9.8 | RentnerPDF v1.9.9 | RentnerPDF v1.10.0 | Change vs v1.9.9',
        )
        expect(history).toContain(
            '| HTTP invoice server, timer drift p99 | 8.00 ms at 125.0 PDFs/s | 5.00 ms at 200.0 PDFs/s | 4.00 ms at 250.0 PDFs/s | -20.0% |',
        )
        expect(withHistory.groups).toEqual(comparison.groups)

        const release = {
            ...comparison,
            baseline: {
                version: '1.2.0',
                commit: 'd4f682179b2e5f7839e721d87301ca3a51e75e52',
            },
            candidate: {
                version: '1.2.1',
                commit: '21b348e11bfa350432bbbba5a1f8a4d5a16dac11',
            },
            runUrl: `${repository}/actions/runs/48531847623`,
        }
        const projected = performanceSection(release, options)
        const laterRun = performanceSection(
            { ...release, runUrl: comparison.runUrl },
            options,
        )
        const tableRow = /^\| .+$/gm
        const s13 = projected
            .match(tableRow)
            ?.find((row) => row.startsWith('| HTTP invoice server,'))
        expect(s13).toBe(
            '| HTTP invoice server, timer drift p99 | 5.00 ms at 200.0 PDFs/s | 4.20 ms at 3050.0 PDFs/s | -16.0% | 198 ms at 42 PDFs/s | 280 ms at 34 PDFs/s |',
        )
        expect(projected).toContain(
            'The v1.2.1 HTTP server values are projected for the v1.2.0 runner.',
        )
        const otherRows = /^\| (?!HTTP invoice server,).+$/gm
        expect(projected.match(otherRows)).toEqual(laterRun.match(otherRows))
        expect(laterRun).toContain(
            '| HTTP invoice server, timer drift p99 | 5.00 ms at 200.0 PDFs/s | 4.00 ms at 250.0 PDFs/s | -20.0% |',
        )
        const detailedReport = publishedReport(release, options)
        expect(detailedReport).toContain('### S13 projection')
        expect(detailedReport).toContain('measured 1,896.9 PDFs/s')
        expect(detailedReport).toContain(
            '0.8396, the median of the 12 paired candidate-to-baseline p99 ratios',
        )
        expect(detailedReport).toContain(
            `[Paired S13 measurements](${repository}/actions/runs/48536844471)`,
        )
    })
})
