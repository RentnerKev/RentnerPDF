/** Load scenarios: many S2 invoices per process instead of one document. */
export type LoadScenarioId = 's8' | 's9' | 's13'

interface LoadScenarioBase {
    readonly id: LoadScenarioId
    readonly title: string
    /** How the scenario differs from its definition in 06 – Performance, for the report. */
    readonly note?: string
}

/** The batch sizes and worker counts of one S8 run. */
export interface MassPlan {
    /** Workers (or concurrent renders) of the scaling curve. */
    readonly workers: readonly number[]
    /** Invoices per batch on the scaling curve. */
    readonly scalingBatch: number
    /**
     * The long batch, rendered once with one worker per core (fairness
     * rule 4); `undefined` skips it.
     */
    readonly largeBatch?: number
    /**
     * Workers of the e-invoice batches (`scalingBatch` invoices each) of
     * the libraries with `eInvoice`.
     */
    readonly eInvoiceWorkers: readonly number[]
}

/**
 * S8, mass generation: batches of distinct invoices (`batchInvoice`), pure
 * JavaScript and WebAssembly engines in a `worker_threads` pool, the native
 * engine with concurrent `render()` calls in one process.
 */
export interface MassScenario extends LoadScenarioBase {
    readonly kind: 'mass'
    readonly full: MassPlan
    readonly quick: MassPlan
}

interface ConcurrencyPlan {
    /** Renders in flight at once. */
    readonly levels: readonly number[]
    /** Renders measured per level (after the warm-up). */
    readonly renders: (level: number) => number
    /** Sequential renders before the measurement. */
    readonly warmup: number
}

/** S9: N concurrent `render()` calls of the S2 invoice in one process. */
export interface ConcurrencyScenario extends LoadScenarioBase {
    readonly kind: 'concurrency'
    readonly full: ConcurrencyPlan
    readonly quick: ConcurrencyPlan
}

interface ServerPlan {
    /** `/invoice` requests in flight at once. */
    readonly concurrency: number
    /** Load before the measurement starts. */
    readonly warmupMs: number
    readonly durationMs: number
    /** Pause between two `/health` probes (one probe in flight at a time). */
    readonly probeIntervalMs: number
}

/**
 * S13: an HTTP server (`node:http` on Node.js, `Bun.serve` on Bun) renders
 * S2 invoices at a fixed concurrency while a probe calls `/health`.
 */
export interface ServerScenario extends LoadScenarioBase {
    readonly kind: 'server'
    readonly full: ServerPlan
    readonly quick: ServerPlan
}

export type LoadScenario = MassScenario | ConcurrencyScenario | ServerScenario
