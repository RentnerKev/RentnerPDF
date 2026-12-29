// The engine behind `usePdf()`, `<PdfPreview document>` and `<PdfDownload>`
// without `engine`: one for the page, started by the first render.
import { openConfigured, pdfConfig } from '../engine/pdf-config.ts'
import type { ConfiguredEngine } from '../engine/Types/pdf-config.types.ts'
import { openWorkerEngine } from './client.ts'
import type { WorkerEngine } from './Types/worker-engine.types.ts'

let shared: ConfiguredEngine<WorkerEngine> | undefined

function close({ engine }: ConfiguredEngine<WorkerEngine>): void {
    engine.then(
        (opened) => opened.close(),
        () => undefined,
    )
}

/**
 * The page's shared engine with the options of `configurePdf()`. After a
 * failed start, once its worker breaks or with another configuration, the next
 * render starts another one.
 */
export function sharedWorkerEngine(): Promise<WorkerEngine> {
    const config = pdfConfig()
    if (shared !== undefined) {
        if (shared.config === config) return shared.engine
        close(shared)
    }
    function replace(): void {
        if (shared === opening) shared = undefined
        close(opening)
    }
    const engine = openConfigured(config, (options = {}) =>
        openWorkerEngine(options, replace),
    )
    const opening = { config, engine }
    shared = opening
    engine.catch(replace)
    return engine
}
