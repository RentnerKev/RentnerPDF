import type { Engine } from '../../engine/Types/engine.ts'

/** Options of `renderToPdf` and `renderToPdfDetailed`. */
export interface RenderToPdfOptions {
    /**
     * The engine to render with, from `createEngine()`. Defaults to the
     * engine `render()` uses: the bundled Noto Sans fonts and default
     * options, created on first use.
     */
    readonly engine?: Engine
    /**
     * Aborts the React render (for example a request that was cancelled);
     * the promise rejects with an `ABORTED` error. The engine's own work
     * after React finished is not interrupted.
     */
    readonly signal?: AbortSignal
    /**
     * Fails the render with `ABORTED` when React has not finished after this
     * many milliseconds, for example when data that `use()` waits for never
     * arrives. The timer keeps the process alive until then.
     */
    readonly timeoutMs?: number
}
