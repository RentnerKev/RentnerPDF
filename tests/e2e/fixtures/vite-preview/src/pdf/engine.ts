import {
    createWorkerEngine,
    type WorkerEngine,
    type WorkerEngineOptions,
} from '@rentnerkev/pdf'

/** Where the consumer check copies the package's files, for `assetBaseUrl`. */
export const ASSET_BASE_URL = '/rentnerpdf/'

/** A new worker running `pdf.worker.ts`. */
export function renderWorker(): Worker {
    return new Worker(new URL('./pdf.worker.ts', import.meta.url), {
        type: 'module',
    })
}

/**
 * A worker engine with its own worker; each call starts another one. The
 * engine files come from the Vite plugin.
 */
export function createPdfEngine(
    options: Omit<WorkerEngineOptions, 'worker'> = {},
): Promise<WorkerEngine> {
    return createWorkerEngine({
        worker: renderWorker(),
        ...options,
    })
}

let shared: Promise<WorkerEngine> | undefined

/** The page's engine for previews, created on first use. */
export function pdfEngine(): Promise<WorkerEngine> {
    return (shared ??= createPdfEngine())
}
