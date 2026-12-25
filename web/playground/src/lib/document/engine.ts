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
 * the fonts and caches load once. A failed creation is retried, and a
 * worker that fails later is replaced on the next render.
 */
function playgroundEngine(): Promise<WorkerEngine> {
    if (engine !== undefined) return engine
    // Relative to the page, so the build works below any path.
    const worker = new Worker('lib/render-worker.js', { type: 'module' })
    const created = createWorkerEngine({ worker })
    const current = created.catch((error: unknown) => {
        if (engine === current) engine = undefined
        throw error
    })
    // The engine's connection closes for good when its worker fails, for
    // example with a message it cannot read: the next render needs another.
    function replace(): void {
        if (engine !== current) return
        engine = undefined
        created.then((failed) => failed.close()).catch(() => undefined)
    }
    worker.addEventListener('error', replace)
    worker.addEventListener('messageerror', replace)
    engine = current
    return current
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

/**
 * A signal that aborts with the first of `signals`: `AbortSignal.any`,
 * which Safari before 17.4 and Firefox before 124 lack.
 */
function anySignal(signals: AbortSignal[]): AbortSignal {
    if ('any' in AbortSignal) return AbortSignal.any(signals)
    const controller = new AbortController()
    for (const signal of signals) {
        if (signal.aborted) {
            controller.abort(signal.reason)
            break
        }
        signal.addEventListener(
            'abort',
            () => controller.abort(signal.reason),
            {
                once: true,
            },
        )
    }
    return controller.signal
}

/** What `usePdf` renders the editor's documents with: the worker engine, timed. */
export const playgroundRenderer: PdfRenderer = {
    renderDetailed: async (input, options) => {
        const edit = (input as SourceInput)[sourceSignal]
        const preview = options?.signal
        const signal =
            edit === undefined || preview === undefined
                ? (edit ?? preview)
                : anySignal([edit, preview])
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
export function renderTime(pdf: Uint8Array): number {
    return renderTimes.get(pdf) ?? 0
}
