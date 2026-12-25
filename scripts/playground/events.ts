import type {
    DevEventName,
    DevEvents,
} from '../../web/playground/src/lib/dev/Types/dev-server.types.ts'
import type { DevEventStream } from './Types/playground.types.ts'

const encoder = new TextEncoder()

// A comment line every 15 s keeps idle connections open through proxies
// and lets the server notice closed tabs.
const keepAliveMs = 15_000

/**
 * The development server's event stream (`GET /api/events`): every open
 * page gets the events sent after it connected, as server-sent events.
 */
export function createDevEventStream(): DevEventStream {
    const clients = new Set<ReadableStreamDefaultController<Uint8Array>>()

    const write = (
        client: ReadableStreamDefaultController<Uint8Array>,
        text: string,
    ): void => {
        try {
            client.enqueue(encoder.encode(text))
        } catch {
            clients.delete(client)
        }
    }

    const timer = setInterval(() => {
        for (const client of clients) write(client, ': keep-alive\n\n')
    }, keepAliveMs)
    timer.unref()

    return {
        response: (signal: AbortSignal): Response => {
            let own: ReadableStreamDefaultController<Uint8Array> | undefined
            const body = new ReadableStream<Uint8Array>({
                start(controller) {
                    own = controller
                    clients.add(controller)
                    write(controller, 'retry: 1000\n\n')
                },
                cancel() {
                    if (own !== undefined) clients.delete(own)
                },
            })
            signal.addEventListener('abort', () => {
                if (own === undefined) return
                clients.delete(own)
                try {
                    own.close()
                } catch {
                    // Already closed by the client.
                }
            })
            return new Response(body, {
                headers: {
                    'content-type': 'text/event-stream; charset=utf-8',
                    'cache-control': 'no-store',
                },
            })
        },
        send: <Name extends DevEventName>(
            name: Name,
            data: DevEvents[Name],
        ): void => {
            const text = `event: ${name}\ndata: ${JSON.stringify(data)}\n\n`
            for (const client of clients) write(client, text)
        },
        get size() {
            return clients.size
        },
        close: () => {
            clearInterval(timer)
            for (const client of clients) {
                try {
                    client.close()
                } catch {
                    // Already closed by the client.
                }
            }
            clients.clear()
        },
    }
}
