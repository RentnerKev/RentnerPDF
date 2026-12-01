import type { PdfRenderer } from '@rentnerkev/pdf/react'
import { createWorkerEngine, type WorkerEngine } from '@rentnerkev/pdf/worker'

let engine: Promise<WorkerEngine> | undefined

/**
 * The playground's engine: WebAssembly in a Web Worker (lib/render-worker.js
 * next to the app), created on first use and reused for every render, so
 * the fonts and caches load once. A failed creation is retried.
 */
function playgroundEngine(): Promise<WorkerEngine> {
    engine ??= createWorkerEngine({
        worker: new Worker('/lib/render-worker.js', { type: 'module' }),
    }).catch((error: unknown) => {
        engine = undefined
        throw error
    })
    return engine
}

/** Milliseconds from the request until each PDF, waiting for the worker included. */
const renderTimes = new WeakMap<Uint8Array, number>()

/** What `usePdf` renders the editor's documents with: the worker engine, timed. */
export const playgroundRenderer: PdfRenderer = {
    renderDetailed: async (input, options) => {
        const worker = await playgroundEngine()
        const started = performance.now()
        const result = await worker.renderDetailed(input, options)
        renderTimes.set(result.pdf, performance.now() - started)
        return result
    },
}

/** How long the PDF took from the request; 0 when unknown. */
export const renderTime = (pdf: Uint8Array): number => renderTimes.get(pdf) ?? 0
