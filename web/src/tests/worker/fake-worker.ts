// Stands in for the global `Worker`: it records the workers that the package
// starts, and tests answer them by hand.
import type { RenderWarning } from '../../engine/Types/render-result.types.ts'
import { WORKER_PROTOCOL } from '../../worker/protocol.ts'
import type { WorkerEngineInit } from '../../worker/Types/protocol.types.ts'
import { recordingPort } from './fakes.ts'

export interface StartedFakeWorker extends ReturnType<typeof recordingPort> {
    readonly url: string
    readonly options: unknown
    readonly terminated: boolean
    /** What the page sent to create the engine. */
    init(): WorkerEngineInit
    /** Answers `init` like a worker whose engine is ready. */
    ready(themeWarnings?: readonly RenderWarning[]): void
    /** Answers the latest render with a PDF of one page. */
    rendered(pdf: Uint8Array): void
}

/** Replaces the global `Worker` until `restore()`; `null` removes it. */
export function replaceWorker(replacement?: null) {
    const scope = globalThis as { Worker?: unknown }
    const original = scope.Worker
    const started: StartedFakeWorker[] = []
    function FakeWorker(url: URL, options: unknown): StartedFakeWorker {
        const port = recordingPort()
        let terminated = false
        const worker: StartedFakeWorker = {
            ...port,
            url: url.href,
            options,
            get terminated() {
                return terminated
            },
            terminate: () => {
                terminated = true
            },
            init: () =>
                (port.posted[0] as unknown as { init: WorkerEngineInit }).init,
            ready: (themeWarnings = []) =>
                port.deliver({
                    protocol: WORKER_PROTOCOL,
                    type: 'ready',
                    id: port.posted[0]?.id,
                    version: '9.8.7-fake',
                    themeWarnings,
                }),
            rendered: (pdf) => {
                const request = port.posted.at(-1) as
                    | { readonly id: number; readonly detailed?: boolean }
                    | undefined
                const result = {
                    pdf,
                    pageCount: 1,
                    warnings: [],
                    diagnostics: [],
                }
                port.deliver({
                    protocol: WORKER_PROTOCOL,
                    id: request?.id,
                    ...(request?.detailed === false
                        ? { type: 'rendered', pdf }
                        : { type: 'renderedDetailed', result }),
                })
            },
        }
        started.push(worker)
        return worker
    }
    if (replacement === null) delete scope.Worker
    else scope.Worker = FakeWorker
    return {
        started,
        restore: () => {
            scope.Worker = original
        },
    }
}
