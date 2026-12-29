// The page's side of the worker protocol. The WebAssembly engine renders
// synchronously in the worker and cannot be interrupted, so the page keeps
// the queue: one request at a time goes to the worker, and a request whose
// signal aborts while it waits is simply never posted. A request that is
// already in the worker finishes there; its answer is dropped.
import { abortedError } from '../engine/abort.ts'
import {
    WORKER_PROTOCOL,
    fromWorkerError,
    isWorkerResponse,
} from './protocol.ts'
import type { BackendProgress } from '../engine/Types/backend.types.ts'
import type {
    PendingRequest,
    WorkerConnection,
    WorkerConnectionOptions,
    WorkerRequestFactory,
} from './Types/connection.types.ts'
import type { WorkerReply } from './Types/protocol.types.ts'
import type {
    RenderWorkerEvent,
    RenderWorkerPort,
} from './Types/worker-engine.types.ts'

function failureMessage(
    event: RenderWorkerEvent,
    missing: string | undefined,
): string {
    // Browsers report a script that did not load without a message.
    if (event.type === 'error' && !event.message && missing) return missing
    return typeof event.message === 'string' && event.message !== ''
        ? `the render worker failed: ${event.message}`
        : 'the render worker failed, or a message could not be read'
}

/** Runs `outcome` for a request that has not settled yet. */
function settle(request: PendingRequest, outcome: () => void): void {
    if (request.settled) return
    request.settled = true
    request.cleanup()
    outcome()
}

/** Connects to a worker that runs `serveRenderWorker()`. */
export function connectWorker(
    port: RenderWorkerPort,
    { missing, onBroken }: WorkerConnectionOptions = {},
): WorkerConnection {
    const waiting: PendingRequest[] = []
    let active: PendingRequest | undefined
    let closed: { readonly reason: unknown } | undefined
    let answered = false
    let nextId = 1

    function post(): void {
        while (active === undefined) {
            if (closed !== undefined) return
            const request = waiting.shift()
            if (request === undefined) return
            active = request
            try {
                const [body, transfer] = request.build()
                if (!request.settled) {
                    port.postMessage(
                        { ...body, protocol: WORKER_PROTOCOL, id: request.id },
                        transfer,
                    )
                    return
                }
            } catch (error) {
                settle(request, () => request.reject(error))
            }
            if (active === request) active = undefined
        }
    }

    function onMessage(event: RenderWorkerEvent): void {
        const { data } = event
        if (!isWorkerResponse(data) || data.id !== active?.id) return
        answered = true
        if (data.type === 'progress') {
            if (!active.settled) {
                const { stage, page, pages, fraction } = data
                active.progress?.(stage, page, pages, fraction)
            }
            return
        }
        const request = active
        active = undefined
        try {
            if (data.type === 'failed') {
                const error = fromWorkerError(data.error)
                settle(request, () => request.reject(error))
            } else {
                settle(request, () => request.resolve(data))
            }
        } finally {
            // A malformed answer must not stall the requests behind it.
            post()
        }
    }

    function close(reason: unknown): void {
        if (closed !== undefined) return
        closed = { reason }
        port.removeEventListener('message', onMessage)
        port.removeEventListener('messageerror', onFailure)
        port.removeEventListener('error', onFailure)
        const pending = active === undefined ? waiting : [active, ...waiting]
        active = undefined
        waiting.length = 0
        for (const request of pending) {
            settle(request, () => request.reject(reason))
        }
    }

    // A worker that cannot load its script, throws outside a request or
    // sends a message that cannot be read leaves its requests unanswered.
    // The engine reports the error through its requests, so the browser
    // need not report it on the page as well (Firefox does by default).
    function onFailure(event: RenderWorkerEvent): void {
        event.preventDefault?.()
        close(new Error(failureMessage(event, answered ? undefined : missing)))
        onBroken?.()
    }

    port.addEventListener('message', onMessage)
    port.addEventListener('messageerror', onFailure)
    port.addEventListener('error', onFailure)
    port.start?.()

    function enqueue(
        build: WorkerRequestFactory,
        signal?: AbortSignal,
        progress?: BackendProgress,
    ): Promise<WorkerReply> {
        return new Promise<WorkerReply>((resolve, reject) => {
            if (closed !== undefined) {
                reject(closed.reason)
                return
            }
            if (signal?.aborted === true) {
                reject(abortedError(signal.reason))
                return
            }
            function onAbort(): void {
                const index = waiting.indexOf(pending)
                if (index !== -1) waiting.splice(index, 1)
                settle(pending, () => reject(abortedError(signal?.reason)))
            }
            const pending: PendingRequest = {
                id: nextId++,
                build,
                resolve,
                reject,
                progress,
                cleanup: () => signal?.removeEventListener('abort', onAbort),
                settled: false,
            }
            signal?.addEventListener('abort', onAbort, { once: true })
            waiting.push(pending)
            post()
        })
    }

    return { request: enqueue, close }
}
