import {
    createWorkerEngine,
    type RenderInput,
    type WorkerEngine,
} from '@rentnerkev/pdf'
import type { PdfRenderer } from '@rentnerkev/pdf/react'

let engine: Promise<WorkerEngine> | undefined

/**
 * The playground's engine: WebAssembly in a Web Worker (lib/render-worker.js
 * next to the app), created on first use and reused for every render, so
 * the fonts and caches load once. A failed creation is retried.
 */
function playgroundEngine(): Promise<WorkerEngine> {
    engine ??= createWorkerEngine({
        // Relative to the page, so the build works below any path.
        worker: new Worker('lib/render-worker.js', { type: 'module' }),
    }).catch((error: unknown) => {
        engine = undefined
        throw error
    })
    return engine
}

/** Milliseconds from the request until each PDF, waiting for the worker included. */
const renderTimes = new WeakMap<Uint8Array, number>()

const sourceSignal = Symbol('playground source signal')
type SourceInput = RenderInput & { readonly [sourceSignal]?: AbortSignal }

/** Ties the compiled input to its edit, even if another edit exports equal IR. */
export function bindSource(
    input: RenderInput,
    signal: AbortSignal,
): RenderInput {
    return { ...input, [sourceSignal]: signal } as SourceInput
}

/** What `usePdf` renders the editor's documents with: the worker engine, timed. */
export const playgroundRenderer: PdfRenderer = {
    renderDetailed: async (input, options) => {
        const edit = (input as SourceInput)[sourceSignal]
        const preview = options?.signal
        const signal =
            edit === undefined || preview === undefined
                ? (edit ?? preview)
                : AbortSignal.any([edit, preview])
        signal?.throwIfAborted()
        try {
            const worker = await playgroundEngine()
            signal?.throwIfAborted()
            const started = performance.now()
            const result = await worker.renderDetailed(input, {
                ...options,
                signal,
            })
            signal?.throwIfAborted()
            renderTimes.set(result.pdf, performance.now() - started)
            return result
        } catch (error) {
            signal?.throwIfAborted()
            throw error
        }
    },
}

/** How long the PDF took from the request; 0 when unknown. */
export const renderTime = (pdf: Uint8Array): number => renderTimes.get(pdf) ?? 0
