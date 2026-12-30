// The engine behind `usePdf()`, `<PdfPreview document>` and `<PdfDownload>`
// without `engine`, and behind `openInvoice()` in a browser: one for the page,
// started by the first render.
import { raceAbort } from '../engine/abort.ts'
import { openConfigured, pdfConfig } from '../engine/pdf-config.ts'
import type { PdfRenderer } from '../react/Types/preview.types.ts'
import { openWorkerEngine } from './client.ts'
import type { SharedEngine } from './Types/shared-engine.types.ts'
import type { WorkerEngine } from './Types/worker-engine.types.ts'

let shared: SharedEngine | undefined

function close({ engine }: SharedEngine): void {
    engine.then(
        (opened) => opened.close(),
        () => undefined,
    )
}

/** The page's engine, or a new one if that has other options. */
function currentEngine(): SharedEngine {
    const config = pdfConfig()
    const previous = shared
    if (previous !== undefined && previous.config === config) return previous
    function replace(): void {
        if (shared === opening) shared = undefined
        close(opening)
    }
    const engine = openConfigured(config, true, (options = {}) =>
        openWorkerEngine(options, replace),
    )
    const opening: SharedEngine = { config, engine, renders: 0 }
    shared = opening
    engine.catch(replace)
    // Its renders still finish. The last one closes it.
    if (previous?.renders === 0) close(previous)
    return opening
}

/**
 * The page's shared engine with the options of `configurePdf()`. After a
 * failed start, once its worker breaks or with another configuration, the next
 * render starts another one.
 */
export function sharedWorkerEngine(): Promise<WorkerEngine> {
    return currentEngine().engine
}

/**
 * Gives `run` the page's shared engine, which stays open until it is done.
 * Once `signal` aborts, it no longer waits for the start of the engine, which
 * goes on for others.
 */
export async function withSharedEngine<Result>(
    run: (engine: WorkerEngine) => Promise<Result>,
    signal?: AbortSignal,
): Promise<Result> {
    const current = currentEngine()
    current.renders += 1
    try {
        return await run(await raceAbort(current.engine, signal))
    } finally {
        current.renders -= 1
        if (current !== shared && current.renders === 0) close(current)
    }
}

/** Renders with the page's shared engine. */
export const sharedRenderer: PdfRenderer = {
    renderDetailed: (input, options) =>
        withSharedEngine(
            (engine) => engine.renderDetailed(input, options),
            options?.signal,
        ),
}
