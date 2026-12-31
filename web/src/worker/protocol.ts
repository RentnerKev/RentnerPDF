// The messages between the page and a render worker (`createWorkerEngine()`
// and `serveRenderWorker()`):
// requests carry an id that the answer repeats, and only plain data crosses.
// Buffers the encoder creates and the PDF are transferred. The caller's
// buffers are copied when a render or font is requested, so they stay
// usable and later changes do not reach a request that waits.
import {
    readEngineError,
    uncheckedEngineErrorData,
    withEngineErrorData,
} from '../engine/errors.ts'
import type { RenderWorkerPort } from './Types/worker-engine.types.ts'
import type {
    WorkerError,
    WorkerProtocol,
    WorkerRequest,
    WorkerResponse,
} from './Types/protocol.types.ts'

export const WORKER_PROTOCOL: WorkerProtocol = 'rentnerpdf-worker/1'

const requestTypes: ReadonlySet<unknown> = /* @__PURE__ */ new Set([
    'init',
    'render',
    'renderMarkup',
    'markupDebugPaths',
    'registerFont',
    'exportPages',
    'mergePdfs',
    'encryptPdf',
    'getInvoiceFile',
])
const responseTypes: ReadonlySet<unknown> = /* @__PURE__ */ new Set([
    'ready',
    'rendered',
    'renderedDetailed',
    'markupDebugPaths',
    'invoiceFile',
    'fontRegistered',
    'failed',
    'progress',
])

function isMessage(
    value: unknown,
    types: ReadonlySet<unknown>,
): value is { readonly type: string; readonly id: number } {
    return (
        typeof value === 'object' &&
        value !== null &&
        Reflect.get(value, 'protocol') === WORKER_PROTOCOL &&
        types.has(Reflect.get(value, 'type')) &&
        typeof Reflect.get(value, 'id') === 'number'
    )
}

/** Whether a message is a request of this protocol; others are ignored. */
export function isWorkerRequest(value: unknown): value is WorkerRequest {
    return isMessage(value, requestTypes)
}

/** Whether a message is a response of this protocol; others are ignored. */
export function isWorkerResponse(value: unknown): value is WorkerResponse {
    return isMessage(value, responseTypes)
}

/** Whether `value` can serve as one end of a render worker channel. */
export function isWorkerPort(value: unknown): value is RenderWorkerPort {
    return (
        typeof value === 'object' &&
        value !== null &&
        typeof Reflect.get(value, 'postMessage') === 'function' &&
        typeof Reflect.get(value, 'addEventListener') === 'function' &&
        typeof Reflect.get(value, 'removeEventListener') === 'function'
    )
}

/** A thrown value as it crosses to the page, with its engine error data. */
export function toWorkerError(error: unknown): WorkerError {
    if (!(error instanceof Error)) {
        return { name: 'Error', message: String(error) }
    }
    // The worker's errors come from the engine alone, so their data is
    // plain. `fromWorkerError` checks it on the page, which keeps that
    // check out of worker bundles.
    const data = uncheckedEngineErrorData(error)
    return {
        name: error.name,
        message: error.message,
        ...(error.stack === undefined ? {} : { stack: error.stack }),
        ...(typeof data === 'object' && data !== null
            ? { rentnerpdf: data }
            : {}),
    }
}

/**
 * The error a worker reported, rebuilt on the page with its engine error
 * data, which `toRentnerPdfError` turns into a `RentnerPdfError`.
 */
export function fromWorkerError(reported: WorkerError | undefined): Error {
    // Answers come from another realm: read only string fields.
    function field(name: string): string | undefined {
        const value: unknown =
            typeof reported === 'object' && reported !== null
                ? Reflect.get(reported, name)
                : undefined
        return typeof value === 'string' ? value : undefined
    }
    const error = new Error(
        field('message') ?? 'the render worker reported an unreadable error',
    )
    error.name = field('name') ?? 'Error'
    const stack = field('stack')
    if (stack !== undefined) error.stack = stack
    const data = readEngineError(reported)
    return data === undefined ? error : withEngineErrorData(error, data)
}

/**
 * The bytes in a buffer of their own that can be transferred: `bytes` when
 * they span a whole `ArrayBuffer`, otherwise a copy (a view into a larger
 * buffer, such as a pooled Node.js `Buffer`, must not take that buffer
 * along).
 */
export function transferable(bytes: Uint8Array): Uint8Array<ArrayBuffer> {
    const { buffer } = bytes
    return buffer instanceof ArrayBuffer &&
        bytes.byteOffset === 0 &&
        bytes.byteLength === buffer.byteLength
        ? (bytes as Uint8Array<ArrayBuffer>)
        : new Uint8Array(bytes)
}
