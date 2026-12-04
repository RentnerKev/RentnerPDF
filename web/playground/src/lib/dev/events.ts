import type { DevEventName, DevEvents } from './Types/dev-server.ts'

export type DevEventHandlers = {
    readonly [Name in DevEventName]: (data: DevEvents[Name]) => void
}

/**
 * Listens to the development server's events (`GET /api/events`, sent
 * after rebuilds). The browser reconnects after the server restarts.
 * Returns a function that closes the connection.
 */
export function listenToDevServer(handlers: DevEventHandlers): () => void {
    // `bun run playground:dev` builds with "true", static builds with
    // "false": the bundler drops the rest of the function from them.
    if (process.env.PLAYGROUND_DEV !== 'true') return () => undefined
    const source = new EventSource('/api/events')
    const names: readonly DevEventName[] = [
        'reload',
        'build-failed',
        'app-file',
    ]
    for (const name of names) {
        source.addEventListener(name, (event) => {
            let data: unknown
            try {
                data = JSON.parse((event as MessageEvent<string>).data)
            } catch {
                return
            }
            ;(handlers[name] as (value: unknown) => void)(data)
        })
    }
    return () => source.close()
}
