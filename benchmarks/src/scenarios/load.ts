import type {
    ConcurrencyScenario,
    LoadScenario,
    LoadScenarioId,
    MassScenario,
    ServerScenario,
} from './Types/load.types.ts'

/** Fixed worker count and batch size for like-for-like timing and memory. */
export const referenceMassRun = { workers: 4, documents: 1_000 } as const

export const massScenario: MassScenario = {
    id: 's8',
    kind: 'mass',
    title: 'Mass generation: batches of 1,000 and 10,000 distinct S2 invoices',
    full: {
        workers: [1, 2, 4, 8, 16],
        scalingBatch: referenceMassRun.documents,
        largeBatch: 10_000,
        eInvoiceWorkers: [1, referenceMassRun.workers],
    },
    quick: { workers: [1, 2], scalingBatch: 24, eInvoiceWorkers: [1] },
    note: 'Libraries that render on the calling thread run in a `worker_threads` pool (one engine per worker). The native engine measures concurrent `render()` calls and `renderMany()` on one engine. The 10,000-invoice batch runs with one worker per available CPU. RentnerPDF also renders e-invoice batches that embed Factur-X XML.',
}

export const concurrencyScenario: ConcurrencyScenario = {
    id: 's9',
    kind: 'concurrency',
    title: 'Concurrency: N parallel render() calls of the S2 invoice in one process',
    full: {
        levels: [1, 4, 16, 64],
        renders: (level) => Math.max(400, level * 10),
        warmup: 20,
    },
    quick: { levels: [1, 4], renders: (level) => level * 4, warmup: 2 },
    note: 'All libraries in one process without worker pools (S8 measures pools). Latency is the time from the call to its result.',
}

export const serverScenario: ServerScenario = {
    id: 's13',
    kind: 'server',
    title: 'Event-loop blocking under load: an HTTP server renders S2 invoices while a probe calls /health',
    full: {
        concurrency: 8,
        warmupMs: 2_000,
        durationMs: 10_000,
        probeIntervalMs: 10,
    },
    quick: {
        concurrency: 4,
        warmupMs: 300,
        durationMs: 1_500,
        probeIntervalMs: 10,
    },
    note: 'Node.js serves with `node:http`, Bun with `Bun.serve`; the load generator is the Bun orchestrator in its own process. Event-loop delay: `monitorEventLoopDelay` (Node.js only) and a timer-drift probe (a 1 ms timer chain, lateness per tick) in every runtime.',
}

export const loadScenarios: Record<LoadScenarioId, LoadScenario> = {
    s8: massScenario,
    s9: concurrencyScenario,
    s13: serverScenario,
}

export function isLoadScenarioId(value: string): value is LoadScenarioId {
    return Object.hasOwn(loadScenarios, value)
}
