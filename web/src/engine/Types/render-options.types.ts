import type { PdfEncryption } from './encryption.types.ts'
import type { RenderResult, RenderWarning } from './render-result.types.ts'

/**
 * The stages of a render, in order: `read` (the document and its images,
 * SVGs, letterheads and attachments), `layout` (styles, text shaping, line
 * and page breaks), `write` (drawing the pages into the PDF), `finish`
 * (embedding fonts and images, writing the file) and `done`. A minor
 * release may add stages before `done`, so give labels for them a fallback.
 */
export type RenderStage = 'read' | 'layout' | 'write' | 'finish' | 'done'

/**
 * Where a render is, as `RenderOptions.onProgress` receives it, for a
 * progress bar (`fraction`) or a label like "page 4 of 134".
 */
export interface RenderProgress {
    readonly stage: RenderStage
    /**
     * Pages done in this stage: laid out while the pages break (`layout`,
     * absent while text is shaped), written (`write`), or all of them
     * (`finish` and `done`).
     */
    readonly page?: number
    /** The page count, known once the layout is done: from `write` on. */
    readonly pages?: number
    /**
     * An estimate of the share of the render that is done, from 0 to 1:
     * each stage has a fixed share, and within a stage the shaped text and
     * the written pages count. It never decreases and is 1 when `done`. How
     * it is estimated may change in a minor release.
     */
    readonly fraction: number
}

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
    /**
     * Receives the render's progress once the engine works on the document
     * (components are evaluated before). Updates come at most every 100 ms
     * and with each new stage; a render that finishes within 100 ms only
     * reports `done`. How often they come may change. A render that
     * succeeds always reports `done` before its promise settles; a failed or
     * cancelled one stops reporting. The
     * native engine reports on the event loop while it renders. A
     * WebAssembly render blocks its thread: on the page, the updates arrive
     * while the page cannot repaint, so use `createWorkerEngine()` for a
     * live progress bar. `renderSync` reports nothing. If the callback
     * throws, the render goes on without further updates and rejects with
     * that error. A promise it returns is not awaited.
     *
     * ```ts
     * await engine.render(<Report rows={rows} />, {
     *     onProgress: ({ fraction, page, pages }) => {
     *         bar.value = fraction
     *         label.textContent = pages ? `Page ${page} of ${pages}` : ''
     *     },
     * })
     * ```
     */
    readonly onProgress?: (progress: RenderProgress) => void
    /**
     * Receives each warning that `renderDetailed()` returns, once the PDF is
     * finished and before the promise settles. It replaces the `onWarning`
     * of the engine for this render. If it throws, it gets no further
     * warnings and the render rejects with that error. A promise it returns
     * is not awaited.
     *
     * ```ts
     * await engine.render(<Invoice invoice={invoice} />, {
     *     onWarning: ({ code, message }) => log.warn(code, message),
     * })
     * ```
     */
    readonly onWarning?: (warning: RenderWarning) => void
    /**
     * Draws the boxes of the layout over the pages, with their padding and
     * margin, to see why something is where it is. The layout stays the same.
     * It replaces the `debugLayout` of the engine and of the document. The
     * result has a `DEBUG_LAYOUT` warning, and a document with a `standard`
     * fails with `STANDARD_VIOLATION`.
     *
     * ```ts
     * const pdf = await render(<Invoice invoice={invoice} />, {
     *     debugLayout: true,
     * })
     * ```
     */
    readonly debugLayout?: boolean | undefined
    /** Protects the PDF with a password. */
    readonly encryption?: PdfEncryption | undefined
}

/** Options of `renderPreview` and `Engine.renderPreview`. */
export interface PreviewOptions extends Omit<RenderOptions, 'encryption'> {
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
    /**
     * Receives the progress of each document, with its position in the
     * input, like `RenderOptions.onProgress`; documents rendering at the
     * same time report in turns. If it throws, the document it was called
     * for fails with that error.
     */
    readonly onProgress?: (progress: BatchProgress) => void
    /**
     * Receives the warnings of each document, with its position in the
     * input, like `RenderOptions.onWarning`. If it throws, the document it
     * was called for fails with that error.
     */
    readonly onWarning?: (warning: BatchWarning) => void
    /**
     * Protects every PDF of the batch with the same passwords. For a password
     * of its own per document, call `render` for each.
     */
    readonly encryption?: PdfEncryption | undefined
}

/** A warning of a document of a batch. */
export interface BatchWarning extends RenderWarning {
    /** Position of the document in the input, from 0. */
    readonly index: number
}

/** The progress of a document of a batch. */
export interface BatchProgress extends RenderProgress {
    /** Position of the document in the input, from 0. */
    readonly index: number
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
