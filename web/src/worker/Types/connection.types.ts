import type { BackendProgress } from '../../engine/Types/backend.types.ts'
import type { WorkerReply, WorkerRequestBody } from './protocol.types.ts'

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
