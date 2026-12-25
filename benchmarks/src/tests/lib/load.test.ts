import { describe, expect, test } from 'bun:test'
import { mkdtemp, rm, writeFile } from 'node:fs/promises'
import { type AddressInfo, createServer } from 'node:net'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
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
import { probedLoad } from '../../lib/load-client.ts'
import { backendSection } from '../../lib/report-backends.ts'
import { isConcurrencyPoint } from '../../lib/results.ts'
import {
    massSection,
    referenceBatchComparison,
    scaling,
    serverSection,
} from '../../lib/report-load.ts'
import { latencySummary } from '../../lib/stats.ts'
import type {
    MassPoint,
    RunRecord,
    ServerResult,
} from '../../measure/Types/result.types.ts'
import { runJobPoint } from '../../orchestrate/job-point.ts'
import { largeRuns, massRuns, referenceRuns } from '../../orchestrate/mass.ts'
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

    test('repeat only the long batch in the rounds of a release pair', () => {
        expect(largeRuns(massScenario.full, 4)).toEqual([
            { workers: 4, documents: 10_000 },
        ])
        expect(largeRuns(massScenario.quick, 4)).toEqual([])
    })

    test('add the e-invoice batches for libraries that embed e-invoices', () => {
        expect(massRuns(massScenario.full, 4, true).slice(6)).toEqual([
            { workers: 1, documents: 1_000, eInvoice: true },
            { workers: 4, documents: 1_000, eInvoice: true },
        ])
        expect(massRuns(massScenario.quick, 4, true).slice(2)).toEqual([
            { workers: 1, documents: 24, eInvoice: true },
        ])
    })

    test('repeat the fixed batch of the budgets with e-invoices', () => {
        const batch = { workers: 4, documents: 1_000 }
        expect(referenceRuns()).toEqual([batch])
        expect(referenceRuns(true)).toEqual([
            batch,
            { ...batch, eInvoice: true },
        ])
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
        const eInvoice = {
            ...job,
            library: 'rentnerpdf' as const,
            eInvoice: true,
        }
        expect(parseJob(jobArgv(eInvoice), isMassJob)).toEqual(eInvoice)
        expect(() =>
            parseJob(
                jobArgv({ ...job, eInvoice: 'yes' } as unknown as typeof job),
                isMassJob,
            ),
        ).toThrow('invalid job')
    })
})

function point(workers: number, docsPerSecond: number): MassPoint {
    return {
        workers,
        parallelism: 'workers',
        documents: 1_000,
        wallMs: 1,
        docsPerSecond,
        cpuMsPerDocument: 2,
        maxRssBytes: 1024 ** 2,
        readyRssBytes: 1024 ** 2,
    }
}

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

    test('shows e-invoice batches next to the plain batch of the same size', () => {
        const plain = [
            { ...point(1, 400), parallelism: 'async' as const },
            { ...point(4, 1_000), parallelism: 'async' as const },
        ]
        const eInvoice = [
            {
                ...point(1, 320),
                parallelism: 'async' as const,
                cpuMsPerDocument: 2.5,
                eInvoice: true,
            },
            {
                ...point(4, 900),
                parallelism: 'async' as const,
                cpuMsPerDocument: 3,
                eInvoice: true,
            },
        ]
        const section = massSection([
            {
                library: 'rentnerpdf',
                scenario: 's8',
                runtime: 'node',
                mass: [...plain, ...eInvoice],
                gate: passed,
            },
            {
                library: 'pdfmake',
                scenario: 's8',
                runtime: 'node',
                mass: [point(1, 100)],
                gate: passed,
            },
        ])
        const [main, extra] = section.split('### S8 e-invoices')
        expect(main).toContain(
            '| rentnerpdf | node | pass | concurrent render() | 4 | 1,000 | 1000.0 | 2.50× (63 %) |',
        )
        expect(main).not.toContain('320.0')
        expect(extra).toContain(
            '| rentnerpdf | node | concurrent render() | 1 | 1,000 | 320.0 | 0.80× | 2.50 ms | +0.50 ms (+25 %) |',
        )
        expect(extra).toContain(
            '| rentnerpdf | node | concurrent render() | 4 | 1,000 | 900.0 | 0.90× | 3.00 ms | +1.00 ms (+50 %) |',
        )
        expect(extra).toContain('Plain batches only: pdfmake.')
        expect(scaling(eInvoice[1] as MassPoint, [...plain, ...eInvoice])).toBe(
            '2.81× (70 %)',
        )
        expect(
            massSection([
                {
                    library: 'pdfmake',
                    scenario: 's8',
                    runtime: 'node',
                    mass: plain,
                    gate: passed,
                },
            ]),
        ).not.toContain('### S8 e-invoices')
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
            {
                ...base,
                runtime: 'bun',
                mass: [{ ...point(4, 100), eInvoice: true }],
            },
        ])
        expect(section).toContain(
            '| rentnerpdf-batch | node | 250.0 | 0.50× | 2.0 MiB | 2.00× |',
        )
        // The e-invoice batch of the same size is no baseline.
        expect(section).toContain('| react-pdf | bun | 500.0 | – |')
        expect(section).not.toContain('| rentnerpdf | bun |')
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

function server(pdfsPerSecond: number, p99Ms: number): ServerResult {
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

describe('backend comparisons', () => {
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

describe('S13 load client', () => {
    test('reports a failed /health probe after the load instead of leaving it unhandled', async () => {
        // Drops every /health connection, as a crashed server child or a
        // reset under load does, while /invoice requests keep completing.
        const target = createServer((socket) => {
            socket.once('data', (request) => {
                if (request.toString('latin1').startsWith('GET /health ')) {
                    socket.destroy()
                    return
                }
                socket.end(
                    'HTTP/1.1 200 OK\r\ncontent-length: 2\r\nconnection: close\r\n\r\nok',
                )
            })
        })
        await new Promise<void>((resolve) => {
            target.listen(0, '127.0.0.1', resolve)
        })
        try {
            const { port } = target.address() as AddressInfo
            const start = performance.now()
            const outcome = await probedLoad(
                `http://127.0.0.1:${port}`,
                1,
                300,
                5,
            ).then(
                () => undefined,
                (error: unknown) => error,
            )
            expect(outcome).toBeInstanceOf(Error)
            // The load still ran to its deadline, so no request outlives the
            // measurement.
            expect(performance.now() - start).toBeGreaterThanOrEqual(300)
        } finally {
            target.close()
        }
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

    test('record a child that exits with 0 but prints no valid RESULT line as its error', async () => {
        const directory = await mkdtemp(join(tmpdir(), 'rentnerpdf-job-point-'))
        try {
            const job = {
                library: 'pdfmake' as const,
                concurrency: 1,
                renders: 1,
                warmup: 0,
                out: join(directory, 'out.pdf'),
            }
            async function run(name: string, stdout: string) {
                const script = join(directory, name)
                await writeFile(
                    script,
                    `process.stdout.write(${JSON.stringify(stdout)})\n`,
                )
                return runJobPoint(
                    'bun',
                    script,
                    job,
                    'N=1',
                    isConcurrencyPoint,
                )
            }
            const [silent, truncated] = await Promise.all([
                run('silent.ts', 'library output\n'),
                run('truncated.ts', 'RESULT {"concurrency":\n'),
            ])
            expect(silent).toEqual({
                error: 'N=1: child printed no RESULT line',
            })
            expect(truncated).toEqual({
                error: expect.stringMatching(/^N=1: /),
            })
        } finally {
            await rm(directory, { recursive: true, force: true })
        }
    })
})
