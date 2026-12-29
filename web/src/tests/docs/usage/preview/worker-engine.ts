// Snippets of docs/usage.md: an engine in a Web Worker with own options, and
// with a worker of the application. The snippet test renders with both in Bun
// Workers.

// #region engine
import { createWorkerEngine, type WorkerEngine } from '@rentnerkev/pdf'

// One engine per page, started by the first render.
let engine: Promise<WorkerEngine> | undefined
export function pdfEngine(): Promise<WorkerEngine> {
    return (engine ??= createWorkerEngine({
        theme: { '--color-brand': '#0f766e' },
    }))
}
// #endregion engine

// #region worker
export function engineInOwnWorker(): Promise<WorkerEngine> {
    return createWorkerEngine({
        worker: new Worker(new URL('./pdf.worker.ts', import.meta.url), {
            type: 'module',
        }),
    })
}
// #endregion worker
