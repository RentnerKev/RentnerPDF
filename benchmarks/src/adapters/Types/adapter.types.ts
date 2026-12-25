import type { InstallSize } from '../../lib/install-size.ts'
import type { Parallelism } from '../../measure/Types/result.types.ts'
import type {
    Scenario,
    ScenarioId,
} from '../../scenarios/Types/scenario.types.ts'

/**
 * The libraries, and RentnerPDF's variants: `rentnerpdf` is the own JSX
 * runtime on the native engine, `rentnerpdf-wasm` the same on the
 * WebAssembly engine (S10), `rentnerpdf-factories` the factories and
 * `rentnerpdf-react` the React components (S14).
 */
export type LibraryId =
    | 'react-pdf'
    | 'jspdf'
    | 'pdfkit'
    | 'pdf-lib'
    | 'pdfmake'
    | 'typst'
    | 'rentnerpdf'
    | 'rentnerpdf-batch'
    | 'rentnerpdf-wasm'
    | 'rentnerpdf-factories'
    | 'rentnerpdf-react'

export interface FontFile {
    readonly path: string
    readonly bytes: Uint8Array
}

/** Inputs shared by every adapter, so all libraries embed the same files. */
export interface Assets {
    readonly fonts: { readonly regular: FontFile; readonly bold: FontFile }
    readonly typographyFonts?: readonly Uint8Array[]
    readonly logo: {
        readonly png: Uint8Array
        readonly widthPt: number
        readonly heightPt: number
    }
}

export interface Renderer {
    render(scenario: Scenario): Promise<Uint8Array>
    /** S8: lazily consumes the batch and yields each finished PDF. */
    renderBatch?(
        scenarios: Iterable<Scenario>,
        concurrency: number,
    ): AsyncIterable<{ readonly index: number; readonly pdf: Uint8Array }>
    /** Current linear memory of a WebAssembly engine, in bytes (S10). */
    wasmMemoryBytes?(): number
}

export interface Adapter {
    /** One-time, idiomatic setup such as font registration (warm instance). */
    setup(assets: Assets): Promise<Renderer>
}

export interface Library {
    readonly id: LibraryId
    /** npm package whose version and install size are reported. */
    readonly packageName: string
    /** Additional packages required by this adapter and counted in its install size. */
    readonly requiredPackages?: readonly string[]
    /** Upstream version of a separately categorized reference engine. */
    readonly referenceEngine?: string
    /** Loads only this library, so a child process never pays for the others. */
    load(): Promise<Adapter>
    /** Scenarios the library cannot render yet, with the reason for the report. */
    readonly unsupported?: Partial<Record<ScenarioId, string>>
    /**
     * Why the library cannot run on this machine (for example a missing local
     * build); `undefined` when it can.
     */
    unavailable?(): string | undefined
    /** Install size for libraries that are not installed from npm. */
    installSize?(): Promise<InstallSize>
    /**
     * Measures the JS heap of one render after a full GC, sampled every
     * millisecond (S14); costs one more render.
     */
    readonly heapProbe?: boolean
    /**
     * How S8 renders in parallel: `workers` runs a `worker_threads` pool
     * with one engine per worker (fairness rule 4), `async` keeps
     * concurrent `render()` calls in flight, and `render-many` uses the
     * engine's streaming batch API. Default: `workers`.
     */
    readonly parallelism?: Parallelism
    /**
     * Embeds an invoice scenario's Factur-X XML when it asks for it
     * (`eInvoice`): runs the S8 e-invoice batches.
     */
    readonly eInvoice?: boolean
}
