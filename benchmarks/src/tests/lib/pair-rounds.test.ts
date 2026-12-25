import { describe, expect, test } from 'bun:test'
import {
    medianPoint,
    roundOf,
    roundOrder,
    withRounds,
} from '../../lib/pair-rounds.ts'
import { latencySummary } from '../../lib/stats.ts'
import type {
    BenchmarkResults,
    MassPoint,
    PairRound,
    RunRecord,
    ServerResult,
} from '../../measure/Types/result.types.ts'

function batch(documents: number, docsPerSecond: number): MassPoint {
    return {
        workers: 4,
        parallelism: 'async',
        documents,
        wallMs: (documents / docsPerSecond) * 1000,
        docsPerSecond,
        cpuMsPerDocument: 2,
        maxRssBytes: docsPerSecond,
        readyRssBytes: 1,
    }
}
function server(pdfsPerSecond: number, drift: number): ServerResult {
    return {
        server: 'node:http',
        drift: latencySummary([drift]),
        cpuMs: 1,
        maxRssBytes: 1,
        concurrency: 8,
        durationMs: 1000,
        pdfs: pdfsPerSecond,
        pdfsPerSecond,
        invoiceLatency: latencySummary([drift]),
        health: latencySummary([drift]),
    }
}
const gate = { passed: true, checks: [] }
function results(...records: RunRecord[]): BenchmarkResults {
    return {
        environment: {
            date: '2026-12-23T00:00:00Z',
            commit: 'a'.repeat(40),
            os: 'linux',
            arch: 'x64',
            cpu: 'test',
            cores: 4,
            memoryBytes: 1,
            runtimes: { node: '24.23.0' },
            quick: false,
        },
        libraries: [],
        records,
    }
}

describe('release pair rounds', () => {
    test('each release runs first equally often', () => {
        const first = Array.from({ length: 8 }, (_, round) =>
            roundOrder(round).at(0),
        )
        expect(first.filter((id) => id === 'baseline')).toHaveLength(4)
        expect(roundOrder(0)).toEqual(['baseline', 'candidate'])
        expect(roundOrder(1)).toEqual(['candidate', 'baseline'])
    })

    test('the median covers nested figures and keeps the workload', () => {
        const point = medianPoint([server(10, 5), server(30, 1), server(20, 3)])
        expect(point).toMatchObject({
            server: 'node:http',
            pdfsPerSecond: 20,
            drift: { samples: 1, p99Ms: 3 },
        })
        expect(medianPoint([batch(10, 1), batch(10, 3)]).docsPerSecond).toBe(2)
        expect(() => medianPoint([])).toThrow('at least one round')
        expect(() =>
            medianPoint([
                server(1, 1),
                { ...server(1, 1), server: 'Bun.serve' },
            ]),
        ).toThrow('different workloads')
    })

    test('a round is one valid measurement of the same commit', () => {
        const record: RunRecord = {
            library: 'rentnerpdf',
            scenario: 's8',
            runtime: 'node',
            mass: [batch(10_000, 5)],
            gate,
        }
        const commit = 'a'.repeat(40)
        expect(roundOf(results(record), commit, true)).toEqual({
            first: true,
            mass: batch(10_000, 5),
        })
        expect(
            roundOf(
                results({ ...record, scenario: 's13', server: server(1, 1) }),
                commit,
                false,
            ),
        ).toEqual({ first: false, server: server(1, 1) })
        function rejected(result: BenchmarkResults, message: string) {
            return expect(() => roundOf(result, commit, true)).toThrow(message)
        }
        rejected(results(record, record), 'one measurement')
        rejected(results({ ...record, error: 'crashed' }), 'crashed')
        rejected(
            results({ ...record, gate: { ...gate, passed: false } }),
            'correctness gate',
        )
        rejected(
            results({ ...record, mass: [batch(1_000, 1), batch(10_000, 1)] }),
            'Unexpected measurement',
        )
        expect(() => roundOf(results(record), 'b'.repeat(40), true)).toThrow(
            'another commit',
        )
    })

    test('replace only the native measurement that they repeat', () => {
        const eInvoices = { ...batch(10_000, 1), eInvoice: true }
        const native: RunRecord = {
            library: 'rentnerpdf',
            scenario: 's8',
            runtime: 'node',
            mass: [batch(1_000, 1), batch(10_000, 1), eInvoices],
            gate,
        }
        const wasm: RunRecord = { ...native, library: 'rentnerpdf-wasm' }
        const rounds: PairRound[] = [7, 9, 8].map((rate, index) => ({
            first: index % 2 === 0,
            mass: batch(10_000, rate),
        }))
        const merged = withRounds(
            results(native, wasm),
            's8',
            new Map([['node', rounds]]),
        )
        expect(merged.records[1]).toBe(wasm)
        expect(merged.records[0]?.rounds).toBe(rounds)
        expect(merged.records[0]?.mass).toEqual([
            batch(1_000, 1),
            batch(10_000, 8),
            eInvoices,
        ])
        expect(() =>
            withRounds(results(native), 's13', new Map([['node', rounds]])),
        ).toThrow('No native s13 record for node')
        expect(() =>
            withRounds(
                results({ ...native, mass: [batch(1_000, 1)] }),
                's8',
                new Map([['node', rounds]]),
            ),
        ).toThrow('repeat no batch')
    })
})
