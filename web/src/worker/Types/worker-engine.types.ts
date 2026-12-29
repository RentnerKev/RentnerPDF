/// <reference lib="esnext.disposable" preserve="true" />
import type {
    EngineOptions,
    FontSource,
    RenderInput,
} from '../../engine/Types/engine.types.ts'
import type { PdfSource } from '../../ir/Types/input.types.ts'
import type {
    GetInvoiceFileOptions,
    InvoiceFile,
} from '../../engine/Types/invoice-file.types.ts'
import type {
    ExportPagesOptions,
    MergePdfsOptions,
    MergeSource,
} from '../../engine/Types/page-export.types.ts'
import type {
    PreviewOptions,
    RenderOptions,
} from '../../engine/Types/render-options.types.ts'
import type {
    PdfBytes,
    RenderResult,
    RenderWarning,
} from '../../engine/Types/render-result.types.ts'

/**
 * The parts of the events a render worker channel delivers that the
 * protocol reads: `MessageEvent.data` and `ErrorEvent.message`, and
 * `preventDefault()`, which marks a worker's error as handled.
 */
export interface RenderWorkerEvent {
    readonly type?: string
    readonly data?: unknown
    readonly message?: unknown
    preventDefault?(): void
}

/**
 * One end of the channel between the page and a render worker: a `Worker`
 * on the page, the worker's global scope inside it, or a `MessagePort`.
 * Typed by shape, so the package needs no DOM types.
 */
export interface RenderWorkerPort {
    postMessage(message: unknown, transfer: ArrayBuffer[]): void
    addEventListener(
        type: 'message' | 'messageerror' | 'error',
        listener: (event: RenderWorkerEvent) => void,
    ): void
    removeEventListener(
        type: 'message' | 'messageerror' | 'error',
        listener: (event: RenderWorkerEvent) => void,
    ): void
    /** `MessagePort`: starts delivering messages. */
    start?(): void
    /** `Worker`: stops the worker (`WorkerEngine.close`). */
    terminate?(): void
    /** `MessagePort`: closes the port (`WorkerEngine.close`). */
    close?(): void
}

/**
 * Options of `createWorkerEngine`: the engine options of `createEngine`
 * that can cross to a worker (fonts, theme, limits, `strict`,
 * caches, `wasmModule`, `assetBaseUrl`) and, if it is your own, the worker to
 * render in. The worker always renders on WebAssembly with one thread; a relative
 * `assetBaseUrl` or `wasmModule` URL resolves against the page, not the
 * worker.
 */
export interface WorkerEngineOptions extends Omit<
    EngineOptions,
    'backend' | 'threads'
> {
    /**
     * Your own worker that runs `serveRenderWorker()`, for example
     * `new Worker(new URL('./pdf.worker.ts', import.meta.url), { type: 'module' })`,
     * or a `MessagePort` whose other end is served. Defaults to the worker of
     * the package. The engine owns it: `close()` stops it, and so does a
     * failed `createWorkerEngine`.
     */
    readonly worker?: RenderWorkerPort | undefined
}

/**
 * An engine whose WebAssembly backend renders in a Web Worker, so the page
 * stays responsive. Components are evaluated on the calling thread (they
 * are functions); the IR crosses to the worker and the PDF comes back
 * transferred, without a copy.
 *
 * @experimental Exempt from SemVer in 1.x until promoted, like the rest of
 * the render worker API and its protocol.
 */
export interface WorkerEngine {
    /** The backend the worker renders with. */
    readonly backend: 'wasm'
    /** The version of the worker's WebAssembly engine, like `Engine.version`. */
    readonly version: string
    /** Like `Engine.themeWarnings`. */
    readonly themeWarnings: readonly RenderWarning[]
    /**
     * Evaluates the components on this thread, then renders in the worker.
     * Renders run one at a time in call order. `signal` rejects at once
     * with `ABORTED`; a render that has not reached the worker yet never
     * starts, and a running one finishes in the worker with its result
     * dropped (the WebAssembly engine cannot be interrupted). The bytes of
     * images, SVGs, letterheads and attachments are copied once the
     * components are evaluated, so later changes to the caller's buffers do
     * not reach a render that waits for the worker.
     */
    render(input: RenderInput, options?: RenderOptions): Promise<PdfBytes>
    /** Renders like `render` and also returns the page count and warnings. */
    renderDetailed(
        input: RenderInput,
        options?: RenderOptions,
    ): Promise<RenderResult>
    /**
     * Renders what `PdfPreview` shows while a document is edited, like
     * `Engine.renderPreview`: pass it on from the component's `render`.
     */
    renderPreview(
        input: RenderInput,
        options?: PreviewOptions,
    ): Promise<PdfBytes>
    /**
     * Exports pages of an existing PDF in the worker, like
     * `Engine.exportPages`. The bytes of the source are copied at the call.
     */
    exportPages(
        source: PdfSource,
        options: ExportPagesOptions,
    ): Promise<PdfBytes>
    /**
     * Merges PDFs in the worker, like `Engine.mergePdfs`. The bytes of the
     * sources are copied at the call.
     */
    mergePdfs(
        sources: readonly MergeSource[],
        options?: MergePdfsOptions,
    ): Promise<PdfBytes>
    /**
     * @experimental Reads the embedded invoice XML of a PDF in the worker,
     * like `Engine.getInvoiceFile`. The bytes of the source are copied at
     * the call.
     */
    getInvoiceFile(
        source: PdfSource,
        options?: GetInvoiceFileOptions,
    ): Promise<InvoiceFile | undefined>
    /**
     * Registers another font file in the worker, like
     * `Engine.registerFont`. It takes its turn with the renders: renders
     * that reach the worker after the call use it, earlier ones do not.
     * The caller's bytes are copied at the call.
     */
    registerFont(font: FontSource): Promise<void>
    /**
     * Closes the engine and stops the worker at once, like `Engine.close`:
     * later calls fail with `ENGINE_CLOSED`, renders in progress or
     * waiting reject with `ABORTED` (a render inside the worker stops with
     * the worker; over a `MessagePort` it finishes there and its result is
     * dropped).
     */
    close(): Promise<void>
    /** For `using engine = …`: `close()`. */
    [Symbol.dispose](): void
    /** For `await using engine = …`: `close()`. */
    [Symbol.asyncDispose](): Promise<void>
}
