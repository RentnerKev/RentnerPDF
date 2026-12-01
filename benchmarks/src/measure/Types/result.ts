import type { LibraryId } from '../../adapters/Types/adapter.ts'
import type { ScenarioId } from '../../scenarios/Types/scenario.ts'

export type Runtime = 'bun' | 'node'

export interface TimeSummary {
    readonly samples: number
    readonly medianMs: number
    readonly p95Ms: number
    readonly meanMs: number
    readonly minMs: number
    readonly maxMs: number
    /** Half-width of the 95 % confidence interval of the mean. */
    readonly ci95Ms: number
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

export type CheckStatus = 'passed' | 'failed' | 'skipped'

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

export interface RunRecord {
    readonly library: LibraryId
    readonly scenario: ScenarioId
    readonly runtime: Runtime
    readonly warm?: WarmResult
    readonly cold?: TimeSummary
    readonly gate?: GateResult
    readonly error?: string
    /** Why the library does not render this scenario yet; nothing was measured. */
    readonly unsupported?: string
}

export interface LibraryInfo {
    readonly id: LibraryId
    readonly packageName: string
    readonly version: string
    readonly installBytes: number
    readonly installPackages: number
}

export interface Environment {
    readonly date: string
    readonly commit: string | null
    readonly os: string
    readonly arch: string
    readonly cpu: string
    readonly cores: number
    readonly memoryBytes: number
    readonly runtimes: Partial<Record<Runtime, string>>
    readonly quick: boolean
}

export interface BenchmarkResults {
    readonly environment: Environment
    readonly libraries: readonly LibraryInfo[]
    readonly records: readonly RunRecord[]
}
