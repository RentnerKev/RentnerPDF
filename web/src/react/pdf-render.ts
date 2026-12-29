// The render lifecycle behind `usePdf`, free of React so it can be tested
// on its own: wait until the document has stayed unchanged for
// `debounceMs`, render it with a signal, and drop the result when a newer
// document (or unmounting) cancelled it in the meantime.
import type { RenderProgress } from '../engine/Types/render-options.types.ts'
import type { RenderResult } from '../engine/Types/render-result.types.ts'
import type {
    PdfRenderSchedule,
    PdfRenderState,
    PdfRenderer,
    PdfRendererSource,
} from './Types/preview.types.ts'

/** The state before the first document. */
export const initialPdfState: PdfRenderState = Object.freeze({
    status: 'idle',
    warnings: [],
    diagnostics: [],
})

/** Validates `UsePdfOptions.debounceMs` and applies its default. */
export function debounceDelay(debounceMs: number | undefined): number {
    const delay = debounceMs ?? 200
    if (!(Number.isFinite(delay) && delay >= 0)) {
        throw new RangeError(
            `debounceMs must be a non-negative number of milliseconds; got ${delay}`,
        )
    }
    return delay
}

/** The renderer that an application passed, or else the page's own. */
export async function resolveRenderer(
    engine: PdfRendererSource | undefined,
): Promise<PdfRenderer> {
    // On demand, so an application with its own engine never loads it.
    return engine === undefined
        ? (await import('../worker/shared-engine.ts')).sharedWorkerEngine()
        : typeof engine === 'function'
          ? engine()
          : engine
}

/** `status` changes; everything else stays (React skips the update). */
export function withStatus(status: PdfRenderState['status']) {
    return (state: PdfRenderState): PdfRenderState =>
        state.status === status ? state : { ...state, status }
}

/** A new render starts: `rendering`, without an earlier render's progress. */
export function startRendering(state: PdfRenderState): PdfRenderState {
    const { progress, ...rest } = state
    return state.status === 'rendering' && progress === undefined
        ? state
        : { ...rest, status: 'rendering' }
}

function progressed(progress: RenderProgress) {
    return (state: PdfRenderState): PdfRenderState =>
        state.status === 'rendering' ? { ...state, progress } : state
}

function rendered(result: RenderResult) {
    const state: PdfRenderState = {
        status: 'done',
        revision: Symbol(),
        pdf: result.pdf,
        pageCount: result.pageCount,
        warnings: result.warnings,
        diagnostics: result.diagnostics,
    }
    return () => state
}

function failed(error: unknown) {
    return ({
        progress: _progress,
        ...state
    }: PdfRenderState): PdfRenderState => ({
        ...state,
        status: 'failed',
        error,
    })
}

/**
 * Renders `document` once it has stayed unchanged for `debounceMs` and
 * reports through `update`. Returns the cancellation: it stops the timer,
 * aborts the render (a worker engine never starts it if it is still
 * waiting) and drops its result.
 */
export function schedulePdfRender({
    document,
    engine,
    debounceMs,
    update,
    onRendered,
    onError,
}: PdfRenderSchedule): () => void {
    const controller = new AbortController()
    const { signal } = controller
    update(startRendering)
    async function run(): Promise<void> {
        try {
            const renderer = await resolveRenderer(engine())
            if (signal.aborted) return
            const result = await renderer.renderDetailed(document, {
                signal,
                onProgress: (progress) => {
                    if (!signal.aborted) update(progressed(progress))
                },
            })
            if (signal.aborted) return
            update(rendered(result))
            onRendered?.()
        } catch (error) {
            if (signal.aborted) return
            update(failed(error))
            onError?.(error)
        }
    }
    const timer = setTimeout(() => {
        void run()
    }, debounceMs)
    return () => {
        clearTimeout(timer)
        controller.abort()
    }
}
