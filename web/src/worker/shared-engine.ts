// The engine behind `usePdf()`, `<PdfPreview document>` and `<PdfDownload>`
// without `engine`: one for the page, started by the first render.
import { openWorkerEngine } from './client.ts'
import type { WorkerEngine } from './Types/worker-engine.types.ts'

let shared: Promise<WorkerEngine> | undefined

/**
 * The page's shared engine. After a failed start, or once its worker breaks,
 * the next render starts another one.
 */
export function sharedWorkerEngine(): Promise<WorkerEngine> {
    if (shared !== undefined) return shared
    function replace(): void {
        if (shared === opening) shared = undefined
        opening.then(
            (engine) => engine.close(),
            () => undefined,
        )
    }
    const opening = openWorkerEngine({}, replace)
    shared = opening
    opening.catch(replace)
    return opening
}
