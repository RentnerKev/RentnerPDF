import type { BackendProgress } from '../../engine/Types/backend.types.ts'
import type {
    WorkerEngineFiles,
    WorkerReply,
    WorkerRequestBody,
} from './protocol.types.ts'
import type { RenderWorkerPort } from './worker-engine.types.ts'

export type WorkerRequestFactory = () => readonly [
    body: WorkerRequestBody,
    transfer: ArrayBuffer[],
]

/** The page's side of a render worker: requests in order, one at a time. */
export interface WorkerConnection {
    /**
     * Builds and posts the request after the worker has answered every earlier
     * one, then resolves with the answer.
     * An aborted `signal` rejects at once with `ABORTED`: a request still
     * waiting is never posted, and the answer to a posted one is dropped.
     * `progress` receives the worker's progress messages until then.
     */
    request(
        build: WorkerRequestFactory,
        signal?: AbortSignal,
        progress?: BackendProgress,
    ): Promise<WorkerReply>
    /** Rejects every pending and later request with `reason`. */
    close(reason: unknown): void
}

/** A worker of the application, or the package's with what it needs. */
export interface StartedWorker {
    readonly port: RenderWorkerPort
    /** The files that the worker of the package loads. */
    readonly files?: WorkerEngineFiles
    /** The error for a script that did not load: browsers give no reason. */
    readonly missing?: string
}

export interface WorkerConnectionOptions {
    readonly missing?: string | undefined
    /** Called when the worker fails outside a request and is of no more use. */
    readonly onBroken?: (() => void) | undefined
}

/** A request on its way to the worker or waiting for its answer. */
export interface PendingRequest {
    readonly id: number
    readonly build: WorkerRequestFactory
    readonly resolve: (reply: WorkerReply) => void
    readonly reject: (reason: unknown) => void
    readonly progress?: BackendProgress | undefined
    /** Removes the abort listener; called once the request settled. */
    readonly cleanup: () => void
    settled: boolean
}
