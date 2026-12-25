import type { LibraryId } from '../../adapters/Types/adapter.types.ts'
import type { ScenarioId } from '../../scenarios/Types/scenario.types.ts'

export type Runtime = 'bun' | 'node'

export interface TimeSummary {
    readonly samples: number
    readonly medianMs: number
    readonly p95Ms: number
    readonly meanMs: number
    readonly minMs: number
    readonly maxMs: number
    /** Half-width of the 95 % confidence interval of the mean (Student's t). */
    readonly ci95Ms: number
}

/** Latencies of a load scenario: tail percentiles instead of a CI. */
export interface LatencySummary {
    readonly samples: number
    readonly p50Ms: number
    readonly p99Ms: number
    readonly maxMs: number
    readonly meanMs: number
}

export interface MemoryPeaks {
    /** `process.resourceUsage().maxRSS`, in bytes. */
    readonly maxRssBytes: number
    readonly heapUsedBytes: number
    readonly externalBytes: number
    readonly arrayBuffersBytes: number
    /**
     * JS heap of one render above the heap after a full GC, sampled every
     * millisecond during that render (libraries with `heapProbe`, S14).
     */
    readonly renderHeapBytes?: number
    /**
     * Linear memory of the WebAssembly engine after the last render; it
     * never shrinks, so it is the peak (S10).
     */
    readonly wasmMemoryBytes?: number
}

/** What a warm child process reports on its last stdout line. */
export interface WarmResult {
    readonly setupMs: number
    readonly firstRenderMs: number
    readonly warm: TimeSummary
    readonly throughput: {
        readonly documents: number
        readonly docsPerSecond: number
    }
    readonly memory: MemoryPeaks
    readonly outputBytes: number
    readonly gcBetweenSamples: boolean
}

type CheckStatus = 'passed' | 'failed' | 'skipped'

export interface GateCheck {
    readonly name: string
    readonly status: CheckStatus
    /** Informational checks are reported but do not fail the gate. */
    readonly required: boolean
    readonly detail: string
}

export interface GateResult {
    readonly passed: boolean
    readonly checks: readonly GateCheck[]
}

/** How a library renders in parallel in S8. */
export type Parallelism = 'workers' | 'async' | 'render-many'

/** One S8 batch in its own process. */
export interface MassPoint {
    /** Pool workers or in-flight renders, depending on `parallelism`. */
    readonly workers: number
    readonly parallelism: Parallelism
    readonly documents: number
    readonly wallMs: number
    readonly docsPerSecond: number
    /** User and system CPU time of the whole process (all threads) per document. */
    readonly cpuMsPerDocument: number
    /** `maxRSS` of the process after the batch: setup, workers and batch. */
    readonly maxRssBytes: number
    /** Resident memory when the pool was ready, before the batch. */
    readonly readyRssBytes: number
    /** Every invoice embedded its Factur-X XML (an e-invoice batch). */
    readonly eInvoice?: boolean
}

/** One S9 level in its own process. */
export interface ConcurrencyPoint {
    /** Renders in flight at once. */
    readonly concurrency: number
    readonly documents: number
    readonly wallMs: number
    readonly docsPerSecond: number
    /** Call to result, per render. */
    readonly latency: LatencySummary
    readonly maxRssBytes: number
}

/** What the S13 server measured while the load ran. */
export interface ServerMeasurement {
    readonly server: 'node:http' | 'Bun.serve'
    /** Timer-drift probe: lateness of a 1 ms timer chain, every runtime. */
    readonly drift: LatencySummary
    /** `monitorEventLoopDelay` at 1 ms resolution, Node.js only. */
    readonly eventLoopDelay?: LatencySummary
    readonly cpuMs: number
    readonly maxRssBytes: number
}

/** S13: the server's measurement and what the load generator saw. */
export interface ServerResult extends ServerMeasurement {
    readonly concurrency: number
    readonly durationMs: number
    readonly pdfs: number
    readonly pdfsPerSecond: number
    readonly invoiceLatency: LatencySummary
    readonly health: LatencySummary
}

/**
 * One round of a release pair: the native S8 batch of 10,000 invoices or
 * the S13 server, measured right before or after the other release.
 */
export interface PairRound {
    /** This release ran before the other one in this round. */
    readonly first: boolean
    readonly mass?: MassPoint
    readonly server?: ServerResult
}

export interface RunRecord {
    readonly library: LibraryId
    readonly scenario: ScenarioId
    readonly runtime: Runtime
    readonly warm?: WarmResult
    readonly cold?: TimeSummary
    /** S8: one point per worker count and batch. */
    readonly mass?: readonly MassPoint[]
    /** S9: one point per concurrency level. */
    readonly concurrency?: readonly ConcurrencyPoint[]
    /** S13. */
    readonly server?: ServerResult
    /**
     * The rounds of a release pair. The S8 batch of 10,000 invoices in
     * `mass` and the figures in `server` are then their medians.
     */
    readonly rounds?: readonly PairRound[]
    readonly gate?: GateResult
    readonly error?: string
    /** Why the library does not render this scenario yet; nothing was measured. */
    readonly unsupported?: string
}

export interface LibraryInfo {
    readonly id: LibraryId
    readonly packageName: string
    readonly version: string
    readonly referenceEngine?: string
    readonly installBytes: number
    readonly installPackages: number
}

/** Where a CI run came from, for the published report. */
export interface CiRun {
    readonly provider: 'github-actions'
    readonly runUrl: string
    /** Hosted runner image and version, such as `ubuntu24 20261124.1`. */
    readonly image?: string
    readonly runner?: 'github-hosted' | 'self-hosted'
    readonly attempt?: string
    /** The job that produced these results. */
    readonly job?: string
}

export interface Environment {
    readonly date: string
    readonly commit: string | null
    readonly os: string
    readonly arch: string
    readonly cpu: string
    readonly cores: number
    readonly availableCores?: number
    readonly memoryBytes: number
    readonly runtimes: Partial<Record<Runtime, string>>
    readonly quick: boolean
    readonly ci?: CiRun
}

export interface BenchmarkResults {
    readonly environment: Environment
    readonly libraries: readonly LibraryInfo[]
    readonly records: readonly RunRecord[]
}
