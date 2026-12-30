// Renders the documents of a page, and the render lifecycle behind `usePdf`,
// free of hooks so it can be tested on its own: wait until the document has stayed unchanged for
// `debounceMs`, render it with a signal, and drop the result when a newer
// document (or unmounting) cancelled it in the meantime.
import { isValidElement, type ReactElement } from 'react'
import type { RenderInput } from '../engine/Types/engine.types.ts'
import type { RenderProgress } from '../engine/Types/render-options.types.ts'
import type {
    PdfBytes,
    RenderResult,
} from '../engine/Types/render-result.types.ts'
import type { PreviewRenderOptions } from '../preview/Types/session.types.ts'
import type { WorkerEngine } from '../worker/Types/worker-engine.types.ts'
import type {
    PdfDocumentInput,
    PdfPreviewRenderer,
    PdfRenderOptions,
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

/**
 * Loads what renders React components. Only documents with them need it, so
 * other pages never load it.
 */
function loadReactRender(document: PdfDocumentInput) {
    if (!isValidElement(document)) return undefined
    const loading = import('./browser-render.ts')
    // The engine starts meanwhile. The render awaits it and fails with it.
    loading.catch(() => undefined)
    return loading
}

/**
 * Runs `render` with the engine that an application passed, or else with the
 * one of the page, which comes on demand. Rejects once `signal` aborts.
 */
async function withRenderer<
    Renderer extends PdfRenderer | PdfPreviewRenderer,
    Result,
>(
    source: PdfRendererSource<Renderer> | undefined,
    signal: AbortSignal,
    render: (engine: Renderer | WorkerEngine) => Promise<Result>,
): Promise<Result> {
    if (source !== undefined) {
        const engine = await (typeof source === 'function' ? source() : source)
        signal.throwIfAborted()
        return render(engine)
    }
    const { withSharedEngine } = await import('../worker/shared-engine.ts')
    signal.throwIfAborted()
    return withSharedEngine((engine) => {
        signal.throwIfAborted()
        return render(engine)
    })
}

/** The PDF of `document`, with its warnings. */
export function renderPdf(
    document: PdfDocumentInput,
    source: PdfRendererSource | undefined,
    options: PdfRenderOptions,
): Promise<RenderResult> {
    const loading = loadReactRender(document)
    return withRenderer(source, options.signal, async (engine) => {
        const react = await loading
        return react === undefined
            ? engine.renderDetailed(document as RenderInput, options)
            : react.renderReactDocument(
                  document as ReactElement,
                  engine,
                  options,
              )
    })
}

/** The pages of `document` that a live preview asks for. */
export function renderPages(
    document: PdfDocumentInput,
    source: PdfRendererSource<PdfPreviewRenderer> | undefined,
    options: PreviewRenderOptions,
): Promise<PdfBytes> {
    const loading = loadReactRender(document)
    return withRenderer(source, options.signal, async (engine) => {
        const react = await loading
        return react === undefined
            ? engine.renderPreview(document as RenderInput, options)
            : react.renderReactPages(document as ReactElement, engine, options)
    })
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
            const result = await renderPdf(document, engine(), {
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
