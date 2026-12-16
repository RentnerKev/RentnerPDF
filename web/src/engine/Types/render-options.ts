import type { RenderResult } from './render-result.ts'

/** Options of one render. */
export interface RenderOptions {
    /**
     * Cancels the render: the promise rejects with an `ABORTED` error whose
     * `cause` is the signal's reason. While components are evaluated, no
     * further component runs; async components already running are not
     * interrupted (pass them the signal to stop their own work) and their
     * results are discarded. The native engine stops working on the
     * document at its next page or paragraph. A WebAssembly render blocks
     * its thread, so only a signal that aborted before it started stops it.
     * Use `AbortSignal.timeout(ms)` for a time limit.
     */
    readonly signal?: AbortSignal
}

/** Options of `renderPreview` and `Engine.renderPreview`. */
export interface PreviewOptions extends RenderOptions {
    /**
     * What `PdfPreview` passed to its `render` function as `request`: the
     * pages it shows and what it has of them already. Send it along with
     * the document. Without it, every page is rendered.
     */
    readonly request?: string | undefined
}

/** Options of `Engine.renderMany`. */
export interface BatchOptions {
    /**
     * Cancels the batch: the iteration throws an `ABORTED` error and the
     * documents in progress are cancelled.
     */
    readonly signal?: AbortSignal
    /**
     * Maximum documents being evaluated, rendered or waiting to be read.
     * The batch reads the next input only when a slot is free. Defaults to
     * twice the engine's thread count on native and to 1 on WebAssembly.
     */
    readonly concurrency?: number
    /**
     * Ends the batch at the first document that fails: the iteration
     * throws its error and the documents in progress are cancelled. By
     * default a failed document yields `{ ok: false, error }` and the batch
     * goes on.
     */
    readonly stopOnError?: boolean
}

/** A document of a batch that rendered: its `RenderResult` and position. */
export interface BatchRendered extends RenderResult {
    /** Position of the document in the input, from 0. */
    readonly index: number
    readonly ok: true
}

/** A document of a batch that failed. */
export interface BatchFailed {
    /** Position of the document in the input, from 0. */
    readonly index: number
    readonly ok: false
    /**
     * Why it failed: a `RentnerPdfError` from the engine, or what one of
     * its components threw.
     */
    readonly error: unknown
}

/** What `Engine.renderMany` yields for each document, in input order. */
export type BatchResult = BatchRendered | BatchFailed

/** Cache numbers and the renders in progress, from `Engine.stats()`. */
export interface EngineStats {
    /** Shaped runs of text in the cache. */
    readonly shapedRuns: number
    /** Runs found in the cache since the engine was created. */
    readonly shapedRunHits: number
    /** Cacheable runs that had to be shaped. */
    readonly shapedRunMisses: number
    /** Approximate memory of the cached images, SVGs and letterhead PDFs. */
    readonly imageCacheBytes: number
    /** Renders the engine is working on right now. */
    readonly rendersActive: number
    /** Renders waiting for one of the engine's threads (native backend). */
    readonly rendersQueued: number
}
