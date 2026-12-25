import { describe, expect, test } from 'bun:test'
import { spawnSync } from 'node:child_process'
import { mkdtemp, readFile, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import {
    aggregateOf,
    budgetsPassed,
    evaluateBudgets,
    inTier,
    isDemoted,
    isLoosened,
    limitOf,
    median,
    firstBaselines,
    updateBaselines,
} from '../../budgets/evaluate.ts'
import {
    currentPlatform,
    harnessRuns,
    isBudgetFile,
    isMeasured,
    metricValue,
    parseBaseBudgetFile,
} from '../../budgets/metrics.ts'
import { budgetSummary } from '../../budgets/summary.ts'
import type { Budget, BudgetFile } from '../../budgets/Types/budget.types.ts'
import type {
    BenchmarkResults,
    RunRecord,
    WarmResult,
} from '../../measure/Types/result.types.ts'

const rss: Budget = {
    id: 's2-peak-rss',
    description: 'S2 peak RSS',
    unit: 'bytes',
    metric: {
        kind: 'record',
        library: 'rentnerpdf',
        scenario: 's2',
        runtime: 'node',
        field: 'peak-rss',
    },
    platforms: { linux: { baseline: 100, tolerance: 0.1 } },
    variance: 'test',
}

const drift: Budget = {
    id: 's13-drift-p99',
    description: 'S13 drift',
    unit: 'ms',
    metric: {
        kind: 'record',
        library: 'rentnerpdf',
        scenario: 's13',
        runtime: 'node',
        field: 'drift-p99',
    },
    platforms: { linux: { max: 20 } },
    variance: 'test',
}

const file: BudgetFile = { repeats: 3, budgets: [rss, drift] }
const noAcceptance = { label: false, justifications: {} }

describe('budget limits', () => {
    test('take the lower of baseline bound and max', () => {
        expect(limitOf({ baseline: 100, tolerance: 0.1 })).toBeCloseTo(110)
        expect(limitOf({ max: 20 })).toBe(20)
        expect(limitOf({ baseline: 100, tolerance: 0.5, max: 120 })).toBe(120)
        expect(limitOf(undefined)).toBeUndefined()
    })

    test('count a higher or removed limit as loosened, a new one not', () => {
        const base = { baseline: 100, tolerance: 0.1 }
        expect(isLoosened({ baseline: 101, tolerance: 0.1 }, base)).toBe(true)
        expect(isLoosened({ baseline: 100, tolerance: 0.2 }, base)).toBe(true)
        expect(isLoosened({ baseline: 90, tolerance: 0.1 }, base)).toBe(false)
        expect(isLoosened(undefined, base)).toBe(true)
        expect(isLoosened({ max: 5 }, undefined)).toBe(false)
    })

    test('use the median of the repeats, or the minimum for heap peaks', () => {
        expect(median([3, 1, 2])).toBe(2)
        expect(median([1, 2, 3, 4])).toBe(2.5)
        expect(aggregateOf({}, [11, 7.9, 10.5])).toBe(10.5)
        expect(aggregateOf({ aggregate: 'min' }, [11, 7.9, 10.5])).toBe(7.9)
    })
})

describe('evaluateBudgets', () => {
    test('passes values within their limits', () => {
        const outcomes = evaluateBudgets({
            file,
            platform: 'linux',
            samples: { 's2-peak-rss': [105, 120, 100], 's13-drift-p99': [4] },
            acceptance: noAcceptance,
        })
        expect(outcomes.map((outcome) => outcome.status)).toEqual([
            'pass',
            'pass',
        ])
        expect(outcomes[0]?.value).toBe(105)
        expect(budgetsPassed(outcomes)).toBe(true)
    })

    test('fails a regression and a missing measurement', () => {
        const outcomes = evaluateBudgets({
            file,
            platform: 'linux',
            samples: { 's2-peak-rss': [120, 121, 119] },
            acceptance: noAcceptance,
        })
        expect(outcomes.map((outcome) => outcome.status)).toEqual([
            'fail',
            'not measured',
        ])
        expect(budgetsPassed(outcomes)).toBe(false)
    })

    test('accepts a regression only with the label and a justification', () => {
        const samples = { 's2-peak-rss': [130], 's13-drift-p99': [1] }
        const justified = {
            label: false,
            justifications: { 's2-peak-rss': 'a deliberate cache' },
        }
        expect(
            evaluateBudgets({
                file,
                platform: 'linux',
                samples,
                acceptance: justified,
            })[0]?.status,
        ).toBe('fail')
        const outcome = evaluateBudgets({
            file,
            platform: 'linux',
            samples,
            acceptance: { ...justified, label: true },
        })[0]
        expect(outcome?.status).toBe('accepted')
        expect(outcome?.justification).toBe('a deliberate cache')
    })

    test('needs acceptance for a loosened or removed budget', () => {
        const base: BudgetFile = {
            repeats: 3,
            budgets: [
                {
                    ...rss,
                    platforms: { linux: { baseline: 90, tolerance: 0.1 } },
                },
                drift,
            ],
        }
        const outcomes = evaluateBudgets({
            file: { repeats: 3, budgets: [rss] },
            base,
            platform: 'linux',
            samples: { 's2-peak-rss': [95] },
            acceptance: noAcceptance,
        })
        expect(outcomes.map((outcome) => [outcome.id, outcome.status])).toEqual(
            [
                ['s2-peak-rss', 'fail'],
                ['s13-drift-p99', 'fail'],
            ],
        )
        expect(outcomes[0]?.loosened).toBe(true)
    })

    test('checks only pull-request budgets in a pull-request run', () => {
        const tiered: BudgetFile = {
            repeats: 3,
            budgets: [{ ...rss, tier: 'pull-request' }, drift],
        }
        const outcomes = evaluateBudgets({
            file: tiered,
            platform: 'linux',
            samples: { 's2-peak-rss': [100] },
            acceptance: noAcceptance,
            tier: 'pull-request',
        })
        expect(outcomes.map((outcome) => [outcome.id, outcome.status])).toEqual(
            [['s2-peak-rss', 'pass']],
        )
        expect(inTier(drift, 'pull-request')).toBe(false)
        expect(inTier(drift, 'full')).toBe(true)
        expect(
            evaluateBudgets({
                file: tiered,
                platform: 'linux',
                samples: { 's2-peak-rss': [100], 's13-drift-p99': [5] },
                acceptance: noAcceptance,
            }).map((outcome) => outcome.status),
        ).toEqual(['pass', 'pass'])
    })

    test('needs acceptance for a budget moved out of the pull-request checks', () => {
        const base: BudgetFile = {
            repeats: 3,
            budgets: [{ ...rss, tier: 'pull-request' }, drift],
        }
        const pullRequest = evaluateBudgets({
            file,
            base,
            platform: 'linux',
            samples: {},
            acceptance: noAcceptance,
            tier: 'pull-request',
        })
        expect(
            pullRequest.map((outcome) => [
                outcome.id,
                outcome.status,
                outcome.detail,
            ]),
        ).toEqual([
            [
                's2-peak-rss',
                'fail',
                'moved from the pull-request checks to the full run',
            ],
        ])
        expect(isDemoted(rss, { ...rss, tier: 'pull-request' })).toBe(true)
        expect(isDemoted({ ...rss, tier: 'pull-request' }, rss)).toBe(false)
        const full = evaluateBudgets({
            file,
            base,
            platform: 'linux',
            samples: { 's2-peak-rss': [100], 's13-drift-p99': [5] },
            acceptance: {
                label: true,
                justifications: { 's2-peak-rss': 'too noisy for every PR' },
            },
        })
        expect(full[0]?.loosened).toBe(true)
        expect(full[0]?.status).toBe('accepted')
    })

    test('skips budgets without a limit on the platform', () => {
        const outcomes = evaluateBudgets({
            file,
            platform: 'windows',
            samples: {},
            acceptance: noAcceptance,
        })
        expect(outcomes.every((outcome) => outcome.status === 'no limit')).toBe(
            true,
        )
        expect(budgetsPassed(outcomes)).toBe(true)
    })

    test('writes medians as new baselines and keeps tolerances', () => {
        const updated = updateBaselines(file, 'linux', {
            's2-peak-rss': [130.4, 128, 131],
            's13-drift-p99': [5],
        })
        expect(updated.budgets[0]?.platforms.linux).toEqual({
            baseline: 130,
            tolerance: 0.1,
        })
        expect(updated.budgets[1]).toEqual(drift)
    })

    test('print how to accept a failing budget', () => {
        const summary = budgetSummary(
            evaluateBudgets({
                file,
                platform: 'linux',
                samples: { 's2-peak-rss': [130], 's13-drift-p99': [1] },
                acceptance: noAcceptance,
            }),
            { platform: 'linux', repeats: 3 },
        )
        expect(summary).toContain('| s2-peak-rss | FAIL |')
        expect(summary).toContain(
            'Performance-Regression-Accepted: s2-peak-rss: <why the regression is worth it>',
        )
    })
})

function warm(medianMs: number, maxRssBytes: number): WarmResult {
    return {
        setupMs: 1,
        firstRenderMs: 1,
        warm: {
            samples: 3,
            medianMs,
            p95Ms: medianMs,
            meanMs: medianMs,
            minMs: medianMs,
            maxMs: medianMs,
            ci95Ms: 0,
        },
        throughput: { documents: 1, docsPerSecond: 1 },
        memory: {
            maxRssBytes,
            heapUsedBytes: 1,
            externalBytes: 1,
            arrayBuffersBytes: 1,
        },
        outputBytes: 1,
        gcBetweenSamples: true,
    }
}

const passed = { passed: true, checks: [] }

function results(records: RunRecord[]): BenchmarkResults {
    return {
        environment: {
            date: '2026-12-01T00:00:00.000Z',
            commit: null,
            os: 'test',
            arch: 'x64',
            cpu: 'test',
            cores: 4,
            memoryBytes: 1,
            runtimes: { node: '24.0.0' },
            quick: false,
        },
        libraries: [],
        records,
    }
}

describe('budget metrics', () => {
    test('read record values and ratios from gated records only', () => {
        const run = results([
            {
                library: 'rentnerpdf',
                scenario: 's2',
                runtime: 'node',
                warm: warm(3, 80),
                gate: passed,
            },
            {
                library: 'pdfmake',
                scenario: 's2',
                runtime: 'node',
                warm: warm(24, 200),
                gate: passed,
            },
            {
                library: 'rentnerpdf',
                scenario: 's4',
                runtime: 'node',
                warm: warm(600, 300),
                gate: { passed: false, checks: [] },
            },
        ])
        expect(metricValue([run], rss.metric)).toBe(80)
        expect(
            metricValue([run], {
                kind: 'ratio',
                numerator: {
                    kind: 'record',
                    library: 'rentnerpdf',
                    scenario: 's2',
                    runtime: 'node',
                    field: 'warm-median',
                },
                denominator: {
                    kind: 'record',
                    library: 'pdfmake',
                    scenario: 's2',
                    runtime: 'node',
                    field: 'warm-median',
                },
            }),
        ).toBe(0.125)
        expect(
            metricValue([run], {
                kind: 'record',
                library: 'rentnerpdf',
                scenario: 's4',
                runtime: 'node',
                field: 'warm-median',
            }),
        ).toBeUndefined()
    })

    test('uses the fixed S8 point and requires timing pairs in one invocation', () => {
        const point = {
            workers: 4,
            documents: 1_000,
            parallelism: 'async' as const,
            wallMs: 1_000,
            docsPerSecond: 1_000,
            cpuMsPerDocument: 2,
            maxRssBytes: 180,
            readyRssBytes: 100,
        }
        const base: RunRecord = {
            library: 'rentnerpdf',
            scenario: 's8',
            runtime: 'node',
            gate: passed,
            mass: [point],
        }
        const batch: RunRecord = {
            ...base,
            library: 'rentnerpdf-batch',
            mass: [
                { ...point, parallelism: 'render-many', documents: 10_000 },
                {
                    ...point,
                    parallelism: 'render-many',
                    wallMs: 1_100,
                    maxRssBytes: 200,
                },
            ],
        }
        const metric = {
            kind: 'record',
            library: 'rentnerpdf-batch',
            scenario: 's8',
            runtime: 'node',
            field: 'batch-wall',
        } as const
        const ratio = {
            kind: 'ratio',
            numerator: metric,
            denominator: { ...metric, library: 'rentnerpdf' },
        } as const
        expect(metricValue([results([base, batch])], ratio)).toBeCloseTo(1.1)
        expect(
            metricValue([results([base]), results([batch])], ratio),
        ).toBeUndefined()
        expect(
            metricValue([results([batch])], {
                ...metric,
                field: 'batch-peak-rss',
            }),
        ).toBe(200)

        // The e-invoice batch of the same size, over the plain one.
        const eInvoices = {
            kind: 'ratio',
            numerator: {
                ...metric,
                library: 'rentnerpdf',
                field: 'batch-e-invoice-wall',
            },
            denominator: { ...metric, library: 'rentnerpdf' },
        } as const
        expect(metricValue([results([base])], eInvoices)).toBeUndefined()
        const both: RunRecord = {
            ...base,
            mass: [point, { ...point, eInvoice: true, wallMs: 1_250 }],
        }
        expect(metricValue([results([both])], eInvoices)).toBeCloseTo(1.25)
        expect(metricValue([results([both, batch])], ratio)).toBeCloseTo(1.1)
    })

    test('measure a budget without any limit for its first baseline', () => {
        const fresh: Budget = { ...rss, id: 'fresh', platforms: {} }
        expect(isMeasured(fresh, 'linux')).toBe(true)
        expect(isMeasured(fresh, 'windows')).toBe(true)
        expect(isMeasured(rss, 'linux')).toBe(true)
        expect(isMeasured(rss, 'windows')).toBe(false)
        const outcomes = evaluateBudgets({
            file: { repeats: 3, budgets: [fresh] },
            platform: 'linux',
            samples: { fresh: [120, 130, 90] },
            acceptance: noAcceptance,
        })
        expect(outcomes).toMatchObject([{ status: 'no limit', value: 120 }])
        expect(budgetsPassed(outcomes)).toBe(true)
        expect(
            budgetSummary(outcomes, { platform: 'linux', repeats: 3 }),
        ).toContain('| fresh | no limit | 120 B | 90 B – 130 B |')
    })

    test('fail a run that got no value for the first baseline', () => {
        const fresh: Budget = { ...rss, id: 'fresh', platforms: {} }
        const outcomes = evaluateBudgets({
            file: { repeats: 3, budgets: [fresh] },
            platform: 'linux',
            samples: {},
            acceptance: noAcceptance,
        })
        expect(outcomes).toMatchObject([{ status: 'not measured' }])
        expect(budgetsPassed(outcomes)).toBe(false)
    })

    test('name the first baseline instead of writing it', () => {
        const fresh: Budget = { ...rss, id: 'fresh', platforms: {} }
        const budgets = { repeats: 3, budgets: [rss, fresh] }
        const samples = { [rss.id]: [130], fresh: [120.4, 130, 90] }
        expect(updateBaselines(budgets, 'linux', samples).budgets[1]).toEqual(
            fresh,
        )
        expect(firstBaselines(budgets, samples)).toEqual([
            { id: 'fresh', baseline: 120 },
        ])
        expect(firstBaselines(budgets, {})).toEqual([])
    })

    test('group record budgets into one harness run per scenario and runtime', () => {
        expect(harnessRuns([rss, drift, { ...rss, id: 'other' }])).toEqual([
            { scenario: 's2', runtime: 'node', libraries: ['rentnerpdf'] },
            { scenario: 's13', runtime: 'node', libraries: ['rentnerpdf'] },
        ])
    })

    test('map the operating system to a budget platform', () => {
        expect(currentPlatform('linux')).toBe('linux')
        expect(currentPlatform('win32')).toBe('windows')
        expect(currentPlatform('darwin')).toBeUndefined()
    })

    test('the committed budget file is valid', async () => {
        const parsed: unknown = JSON.parse(
            await readFile(
                new URL('../../../budgets.json', import.meta.url),
                'utf8',
            ),
        )
        expect(isBudgetFile(parsed)).toBe(true)
    })
})

describe('base budget file', () => {
    // The base branch still budgets a scenario that this branch removed.
    const retired = {
        ...drift,
        id: 's99-drift-p99',
        metric: { ...drift.metric, scenario: 's99' },
    }

    test('treats a base branch without budgets as having none', () => {
        expect(parseBaseBudgetFile({}, 'base.json')).toBeUndefined()
    })

    test('rejects a base file it cannot compare against', () => {
        for (const value of [
            [],
            { budgets: {} },
            { budgets: [{ id: 'no-limits' }] },
            { budgets: [rss, rss] },
        ]) {
            expect(() => parseBaseBudgetFile(value, 'base.json')).toThrow(
                'invalid base budget file: base.json',
            )
        }
    })

    test('keeps base budgets whose scenario no longer exists', () => {
        const base = parseBaseBudgetFile(
            { repeats: 3, budgets: [rss, retired] },
            'base.json',
        )
        const outcomes = evaluateBudgets({
            file: { repeats: 3, budgets: [rss] },
            ...(base === undefined ? {} : { base }),
            platform: 'linux',
            samples: { 's2-peak-rss': [95] },
            acceptance: noAcceptance,
        })
        expect(outcomes.at(-1)).toMatchObject({
            id: 's99-drift-p99',
            status: 'fail',
            detail: 'the budget was removed',
        })
    })

    test('fails the budget command for a removed budget of a removed scenario', async () => {
        const directory = await mkdtemp(join(tmpdir(), 'rentnerpdf-budgets-'))
        try {
            function path(name: string) {
                return join(directory, name)
            }
            await Promise.all([
                writeFile(
                    path('budgets.json'),
                    JSON.stringify({ repeats: 3, budgets: [rss] }),
                ),
                writeFile(
                    path('base.json'),
                    JSON.stringify({ repeats: 3, budgets: [rss, retired] }),
                ),
                writeFile(
                    path('measurements.json'),
                    JSON.stringify({
                        platform: 'linux',
                        samples: { 's2-peak-rss': [95] },
                    }),
                ),
            ])
            const result = spawnSync(
                process.execPath,
                [
                    '--no-env-file',
                    'src/budgets.ts',
                    '--budgets',
                    path('budgets.json'),
                    '--base',
                    path('base.json'),
                    '--from',
                    path('measurements.json'),
                ],
                {
                    cwd: fileURLToPath(new URL('../../../', import.meta.url)),
                    encoding: 'utf8',
                },
            )
            expect(result.stderr + result.stdout).toContain(
                'the budget was removed',
            )
            expect(result.status).toBe(1)
        } finally {
            await rm(directory, { recursive: true, force: true })
        }
    })
})
