import type { BackendId } from '../../bindings/Types/binding.types.ts'
import type { CandidateId } from '../../encoders/Types/encoder.types.ts'
import type { ScenarioId } from '../../generators/Types/scenario.types.ts'

export type RuntimeId = 'node' | 'bun'

/**
 * Measured phases: `build` = JS tree construction, `encode` = JS encoding,
 * `cross` = handing the payload to Rust without decoding, `decode` =
 * crossing + Rust decoding + trivial consumer, `e2e` = build + encode +
 * decode in one go.
 */
export type Phase = 'build' | 'encode' | 'cross' | 'decode' | 'e2e'

/** Times in nanoseconds. */
export interface Timing {
    samples: number
    median: number
    p95: number
    min: number
    max: number
}

export interface WarmResult extends Timing {
    /** Round of the interleaved suite (set by the runner). */
    round?: number
    runtime: RuntimeId
    backend: BackendId
    candidate: CandidateId
    scenario: ScenarioId
    phase: Phase
}

/**
 * Paired end-to-end measurement: all candidates run in rotating order per
 * trial inside one process, so machine drift hits them equally. `ratio` is
 * the median of the per-trial ratios against candidate a (JSON).
 */
export interface PairedResult extends Timing {
    runtime: RuntimeId
    backend: BackendId
    candidate: CandidateId
    scenario: ScenarioId
    ratio: number
    /** 25th and 75th percentile of the per-trial ratios. */
    ratioP25: number
    ratioP75: number
}

/** One fresh process: binding load and the first two end-to-end runs (ms). */
export interface ColdSample {
    runtime: RuntimeId
    backend: BackendId
    candidate: CandidateId
    scenario: ScenarioId
    loadMs: number
    firstMs: number
    secondMs: number
}

/** Memory deltas against a post-GC baseline, in bytes. */
export interface HeapSample {
    runtime: RuntimeId
    backend: BackendId
    candidate: CandidateId
    scenario: ScenarioId
    /** Live JS tree after construction (post-GC). */
    tree: number
    /** Highest heapUsed + arrayBuffers seen while encoding and decoding. */
    peak: number
    /** WASM linear memory after decoding (undefined for native). */
    wasmMemory: number | undefined
}

export interface PayloadSize {
    scenario: ScenarioId
    candidate: CandidateId
    documents: number
    bytes: number
}

export interface CodeSize {
    name: string
    kind: 'js-encoder' | 'wasm-decoder' | 'native-addon'
    bytes: number
    gzip: number
}

export interface Environment {
    date: string
    os: string
    cpu: string
    cores: number
    memoryGb: number
    node: string
    bun: string
    rustc: string
    napi: string
    wasmBindgen: string
}

/** Native Rust-only JSON parser comparison (same IR decoder). */
export interface JsonParserResult {
    input: string
    bytes: number
    parser: 'serde_json' | 'sonic-rs' | 'simd-json'
    medianMs: number
    p95Ms: number
}
