import type { ViewerResponse } from './Types/protocol.types.ts'

interface ViewerWorkerMessageEvent {
    readonly data: unknown
    readonly origin?: string
    readonly source?: unknown
}

interface ViewerWorkerPort {
    addEventListener(
        type: 'message',
        handle: (event: ViewerWorkerMessageEvent) => void,
    ): void
    postMessage(reply: ViewerResponse, transfer: object[]): void
}

// Only the dedicated worker's owner may supply documents. Never listen to
// window, SharedWorker, or ServiceWorker scopes if accidentally imported there.
function resolveDedicatedPort(scope: unknown): ViewerWorkerPort {
    if (
        'window' in globalThis ||
        'document' in globalThis ||
        'clients' in globalThis ||
        'onconnect' in globalThis
    )
        throw new Error(
            'The PDF viewer worker requires a dedicated worker scope',
        )
    if (
        typeof scope !== 'object' ||
        scope === null ||
        typeof Reflect.get(scope, 'addEventListener') !== 'function' ||
        typeof Reflect.get(scope, 'postMessage') !== 'function'
    )
        throw new Error(
            'The PDF viewer worker requires a dedicated worker scope',
        )
    return scope as ViewerWorkerPort
}

export const port = resolveDedicatedPort(globalThis)

export function post(reply: ViewerResponse, transfer: object[] = []): void {
    try {
        port.postMessage(reply, transfer)
    } catch (error) {
        console.error('RentnerPDF viewer worker:', error)
    }
}
