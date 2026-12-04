import {
    createWorkerEngine,
    type WorkerEngine,
    type WorkerEngineOptions,
} from '@rentnerkev/pdf'

/** The directory `vite.config.ts` copies the engine files to. */
export const ASSET_BASE_URL = '/rentnerpdf/'

/** A new worker running `pdf.worker.ts`. */
export const renderWorker = (): Worker =>
    new Worker(new URL('./pdf.worker.ts', import.meta.url), { type: 'module' })

/** A worker engine with its own worker; each call starts another one. */
export const createPdfEngine = (
    options: Omit<WorkerEngineOptions, 'worker'> = {},
): Promise<WorkerEngine> =>
    createWorkerEngine({
        worker: renderWorker(),
        assetBaseUrl: ASSET_BASE_URL,
        ...options,
    })

let shared: Promise<WorkerEngine> | undefined

/** The page's engine for previews, created on first use. */
export const pdfEngine = (): Promise<WorkerEngine> =>
    (shared ??= createPdfEngine())
