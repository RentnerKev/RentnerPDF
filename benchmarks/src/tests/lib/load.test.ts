import { describe, expect, test } from 'bun:test'
import {
    batchInvoice,
    batchScenario,
    looksLikePdf,
} from '../../lib/invoice-batch.ts'
import {
    isConcurrencyJob,
    isMassJob,
    jobArgv,
    parseJob,
} from '../../lib/jobs.ts'
import { losses } from '../../lib/losses.ts'
import { missingScenarios, publishedReport } from '../../lib/publish.ts'
import { backendSection } from '../../lib/report-backends.ts'
import {
    massSection,
    referenceBatchComparison,
    scaling,
    serverSection,
} from '../../lib/report-load.ts'
import { latencySummary } from '../../lib/stats.ts'
import type {
    BenchmarkResults,
    MassPoint,
    RunRecord,
    ServerResult,
} from '../../measure/Types/result.ts'
import { massRuns } from '../../orchestrate/mass.ts'
import { failure } from '../../orchestrate/paths.ts'
import { residentBytes } from '../../lib/child-process.ts'
import { invoiceScenario } from '../../scenarios/invoice.ts'
import { massScenario } from '../../scenarios/load.ts'

describe('S8 batches', () => {
    test('render distinct, deterministic invoices', () => {
        expect(batchInvoice(0).number).toBe('RE-2026-00001')
        expect(batchInvoice(9_999).number).toBe('RE-2026-10000')
        expect(batchScenario(7)).toEqual(batchScenario(7))
        expect(batchScenario(1).view.rows).not.toEqual(
            batchScenario(2).view.rows,
        )
        expect(batchScenario(3).expectedText).toContain('Invoice RE-2026-00004')
    })

    test('use the S2 layout', () => {
        const scenario = batchScenario(0)
        expect(scenario.id).toBe(invoiceScenario.id)
        expect(scenario.view.columns).toEqual(invoiceScenario.view.columns)
        expect(scenario.pages).toBe(1)
    })

    test('run the scaling curve, then one worker per core', () => {
        expect(massRuns(massScenario.full, 4)).toEqual([
            { workers: 1, documents: 1_000 },
            { workers: 2, documents: 1_000 },
            { workers: 4, documents: 1_000 },
            { workers: 8, documents: 1_000 },
            { workers: 16, documents: 1_000 },
            { workers: 4, documents: 10_000 },
        ])
        expect(massRuns(massScenario.quick, 4)).toHaveLength(2)
    })

    test('check every output cheaply', () => {
        const pdf = new TextEncoder().encode(
            `%PDF-1.7\n${'x'.repeat(100)}\n%%EOF\n`,
        )
        expect(looksLikePdf(pdf)).toBe(true)
        expect(looksLikePdf(pdf.subarray(0, 60))).toBe(false)
        expect(looksLikePdf(pdf.subarray(0, pdf.length - 7))).toBe(false)
    })
})

describe('load jobs', () => {
    test('round-trip through the command line', () => {
        const job = {
            library: 'pdfmake' as const,
            workers: 4,
            documents: 1_000,
            samples: [0, 999],
            outPrefix: '/tmp/out',
        }
        expect(parseJob(jobArgv(job), isMassJob)).toEqual(job)
        expect(() => parseJob(jobArgv(job), isConcurrencyJob)).toThrow(
            'invalid job',
        )
        expect(() =>
            parseJob(['--job', '{"library":"nope"}'], isMassJob),
        ).toThrow('invalid job')
    })
})

const point = (workers: number, docsPerSecond: number): MassPoint => ({
    workers,
    parallelism: 'workers',
    documents: 1_000,
    wallMs: 1,
    docsPerSecond,
    cpuMsPerDocument: 2,
    maxRssBytes: 1024 ** 2,
    readyRssBytes: 1024 ** 2,
})

const passed = { passed: true, checks: [] }

describe('load report', () => {
    test('shows speedup and efficiency over one worker', () => {
        const points = [point(1, 100), point(4, 300)]
        expect(scaling(points[1] as MassPoint, points)).toBe('3.00× (75 %)')
        expect(scaling(points[0] as MassPoint, points)).toBe('–')
        const section = massSection([
            {
                library: 'pdfmake',
                scenario: 's8',
                runtime: 'node',
                mass: points,
                gate: passed,
            },
        ])
        expect(section).toContain(
            '| pdfmake | node | pass | worker_threads | 4 | 1,000 | 300.0 | 3.00× (75 %) |',
        )
    })

    test('charts gated records at the fixed batch size for the same runtime', () => {
        const base: RunRecord = {
            library: 'rentnerpdf',
            scenario: 's8',
            runtime: 'node',
            mass: [point(4, 500)],
            gate: passed,
        }
        const section = referenceBatchComparison([
            base,
            {
                ...base,
                library: 'rentnerpdf-batch',
                mass: [{ ...point(4, 250), maxRssBytes: 2 * 1024 ** 2 }],
            },
            { ...base, library: 'pdfkit', mass: [point(2, 100)] },
            {
                ...base,
                library: 'pdfmake',
                gate: { passed: false, checks: [] },
            },
            { ...base, library: 'react-pdf', runtime: 'bun' },
        ])
        expect(section).toContain(
            '| rentnerpdf-batch | node | 250.0 | 0.50× | 2.0 MiB | 2.00× |',
        )
        expect(section).toContain('| react-pdf | bun | 500.0 | – |')
        expect(section).toContain('bar [500.00, 250.00]')
        expect(section).toContain('bar [1.00, 2.00]')
        expect(section).not.toContain('pdfkit')
        expect(section).not.toContain('pdfmake')
    })

    test('lists an error with its message', () => {
        const section = serverSection([
            {
                library: 'react-pdf',
                scenario: 's13',
                runtime: 'bun',
                error: 'out of memory',
            },
        ])
        expect(section).toContain('| react-pdf | bun | error |')
        expect(section).toContain('- react-pdf (bun): out of memory')
    })

    test('summarizes latency tails', () => {
        const summary = latencySummary(
            Array.from({ length: 100 }, (_, index) => index + 1),
        )
        expect(summary.p50Ms).toBeCloseTo(50.5)
        expect(summary.p99Ms).toBeCloseTo(99.01)
        expect(summary.maxMs).toBe(100)
    })
})

const server = (pdfsPerSecond: number, p99Ms: number): ServerResult => {
    const latency = latencySummary([p99Ms])
    return {
        server: 'node:http',
        drift: latency,
        cpuMs: 1,
        maxRssBytes: 1,
        concurrency: 8,
        durationMs: 1,
        pdfs: 1,
        pdfsPerSecond,
        invoiceLatency: latency,
        health: latency,
    }
}

describe('published comparisons', () => {
    const records: RunRecord[] = [
        {
            library: 'rentnerpdf',
            scenario: 's13',
            runtime: 'node',
            server: server(500, 4),
            gate: passed,
        },
        {
            library: 'rentnerpdf-wasm',
            scenario: 's13',
            runtime: 'node',
            server: server(200, 26),
            gate: passed,
        },
        {
            library: 'pdfmake',
            scenario: 's13',
            runtime: 'node',
            server: server(300, 110),
            gate: passed,
        },
    ]

    test('list every loss of a RentnerPDF engine', () => {
        expect(losses(records, [])).toEqual([
            '- S13 (node): PDFs/s of pdfmake 300.0, rentnerpdf-wasm 200.0',
        ])
    })

    test('includes jsPDF in the comparisons', () => {
        const competitor: RunRecord = {
            library: 'jspdf',
            scenario: 's13',
            runtime: 'node',
            server: server(550, 110),
            gate: passed,
        }
        expect(losses([...records, competitor], [])).toContain(
            '- S13 (node): PDFs/s of jspdf 550.0, rentnerpdf 500.0',
        )
    })

    test('compare the native and WebAssembly engines', () => {
        const section = backendSection(records)
        expect(section).toContain(
            '| S13 | node | pass / pass | PDFs/s | 500.0 | 200.0 | 0.40× |',
        )
        expect(section).toContain(
            '| S13 | node | pass / pass | timer drift p99 |',
        )
    })
})

describe('child failures', () => {
    const outcome = {
        code: null,
        stdout: '',
        stderr: '',
        wallMs: 7_200_000,
        signal: null,
    }

    test('name a timeout or an out-of-memory kill', () => {
        expect(failure({ ...outcome, signal: 'SIGTERM' })).toBe(
            'killed by SIGTERM after 120 min (timeout or out of memory)',
        )
        expect(
            failure({
                ...outcome,
                signal: 'SIGKILL',
                memoryLimitBytes: 12 * 1024 ** 3,
            }),
        ).toBe(
            "stopped after 120 min at the harness's memory limit (12.0 GiB RSS, three quarters of the machine)",
        )
    })

    test('report a child stopped at its time limit as not finished', () => {
        expect(failure({ ...outcome, signal: 'SIGTERM' }, 7_200_000)).toBe(
            'did not finish within 120 min (the time limit per library and runtime)',
        )
        expect(
            failure(
                { ...outcome, signal: 'SIGKILL', wallMs: 60_000 },
                7_200_000,
            ),
        ).toBe('killed by SIGKILL after 1 min (timeout or out of memory)')
    })

    test('read resident memory from /proc where it exists', () => {
        const rss = residentBytes(process.pid)
        if (process.platform === 'linux') expect(rss).toBeGreaterThan(0)
        else expect(rss).toBeUndefined()
    })

    test('quote the last stderr lines, else the exit code', () => {
        expect(
            failure({
                ...outcome,
                code: 1,
                stderr: ['a', 'b', 'c', 'FATAL heap', ''].join('\n'),
            }),
        ).toBe('b c FATAL heap')
        expect(failure({ ...outcome, code: 134 })).toBe('exit code 134')
    })
})

describe('published report', () => {
    const results = {
        environment: {
            date: '2026-12-01T00:00:00.000Z',
            commit: 'abcdef0123456789',
            os: 'linux',
            arch: 'x64',
            cpu: 'test',
            cores: 4,
            memoryBytes: 1024 ** 3,
            runtimes: { node: '24.0.0' },
            quick: false,
        },
        libraries: [],
        records: [
            {
                library: 'pdfmake',
                scenario: 's13',
                runtime: 'node',
                server: server(300, 110),
                gate: passed,
            },
        ],
    } satisfies BenchmarkResults

    test('names the scenarios that were not measured', () => {
        expect(missingScenarios(results.records)).toEqual([
            'S1',
            'S2',
            'S3',
            'S4',
            'S5',
            'S6',
            'S7',
            'S8',
            'S9',
            'S11',
            'S12',
        ])
    })

    test('marks preliminary numbers only when asked', () => {
        const options = {
            rawData: 'benchmark-results.json',
            repository: 'https://example.com/repo',
        }
        expect(publishedReport([results], options)).not.toContain(
            'Preliminary numbers',
        )
        const report = publishedReport([results], {
            ...options,
            preliminary: true,
        })
        expect(report).toContain('**Preliminary numbers.**')
        expect(report).toContain('Not measured in this run: S1, S2')
        expect(report).toContain(
            'https://example.com/repo/commit/abcdef0123456789',
        )
    })

    test('says how to reproduce it and what the numbers do not say', () => {
        const report = publishedReport([results], {
            rawData: 'benchmark-results.json',
            repository: 'https://example.com/repo',
        })
        expect(report).toContain('## How to reproduce')
        expect(report).toContain('bun run bench:publish <results.json>...')
        expect(report).toContain('## Caveats')
        expect(report).toContain('**Machine measurements.**')
        expect(report).not.toContain('## Local run')
    })

    test('shows notes about the run below the missing scenarios', () => {
        const report = publishedReport([results], {
            rawData: 'benchmark-results.json',
            repository: 'https://example.com/repo',
            notes: ['S11 was cancelled after 4 h.'],
        })
        expect(report.indexOf('S11 was cancelled after 4 h.')).toBeGreaterThan(
            report.indexOf('Not measured in this run'),
        )
    })

    test('shows a local run in a section of its own', () => {
        const local = {
            ...results,
            environment: {
                ...results.environment,
                os: 'win32',
                cpu: 'laptop',
            },
        } satisfies BenchmarkResults
        const report = publishedReport([results], {
            rawData: 'benchmark-results.json',
            repository: 'https://example.com/repo',
            local: [local],
        })
        const section = report.slice(report.indexOf('## Local run'))
        expect(section).toContain('win32 (x64), laptop')
        expect(section).toContain('| pdfmake | node | pass | 110.0 ms |')
        expect(report.indexOf('## Local run')).toBeLessThan(
            report.indexOf('## Caveats'),
        )
    })

    test('does not pair a shared runner with a dedicated runner', () => {
        const options = {
            rawData: 'benchmark-results.json',
            repository: 'https://example.com/repo',
        }
        const dedicated = {
            ...results,
            environment: {
                ...results.environment,
                ci: {
                    provider: 'github-actions',
                    runUrl: 'https://example.com/repo/actions/runs/2',
                    runner: 'self-hosted',
                    image: 'ubuntu26',
                },
            },
            records: [
                {
                    library: 'jspdf',
                    scenario: 's13',
                    runtime: 'node',
                    server: server(550, 110),
                    gate: passed,
                },
            ],
        } satisfies BenchmarkResults
        const hosted = {
            ...results,
            environment: {
                ...results.environment,
                ci: {
                    provider: 'github-actions',
                    runUrl: 'https://example.com/repo/actions/runs/1',
                    runner: 'github-hosted',
                },
            },
        } satisfies BenchmarkResults
        expect(() => publishedReport([hosted, dedicated], options)).toThrow(
            'separate invocations for s13/node',
        )
        const report = publishedReport([dedicated], options)
        expect(report).toContain('**Machine measurements.**')
        expect(report).toContain('self-hosted · ubuntu26')
        expect(report).toContain('| jspdf | node | pass | 110.0 ms |')
    })
})
