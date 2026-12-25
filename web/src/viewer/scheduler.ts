// One worker owns the document. Serialize extraction, rasterization and
// export, coalescing duplicate in-flight work and letting visible pages
// preempt background search.
import { abortedError, throwIfAborted } from '../engine/abort.ts'
import type { Cache } from './page-cache.ts'
import type { PageRenderer } from './Types/document.types.ts'
import type { PdfPageOptions } from './Types/viewer.types.ts'

type Waiter<T> = readonly [
    background: boolean,
    readOnly: boolean,
    resolve: (value: T) => void,
    reject: (reason: unknown) => void,
    cleanup: () => void,
]

type PageJob = [
    key: string,
    background: boolean,
    waiters: Waiter<unknown>[],
    execute: () => Promise<() => void>,
    rejectAll: (reason: unknown) => void,
    isPage: boolean,
]

/**
 * How many milliseconds a job may take before other work stops it. A new
 * worker, which has to open the document again, takes at least as long.
 */
const grace = 25

/** Runs the work of a document, whose pages are in the cache `frames`. */
export function createScheduler(
    renderer: Pick<PageRenderer, 'pageTime' | 'interrupt' | 'close'>,
    frames: unknown,
) {
    const waiting: PageJob[] = []
    const inFlight = new Map<string, PageJob>()
    let activeJob: PageJob | undefined
    let activeToken = 0
    let activeSince = 0
    let nextToken = 0
    let closed = false

    async function run(job: PageJob): Promise<void> {
        const token = ++nextToken
        activeJob = job
        activeToken = token
        activeSince = performance.now()
        try {
            const commit = await job[3]()
            if (activeToken === token) {
                if (job[0]) inFlight.delete(job[0])
                activeJob = undefined
                commit()
            }
        } catch (error) {
            if (activeToken === token) {
                if (job[0]) inFlight.delete(job[0])
                activeJob = undefined
                job[4](error)
            }
        } finally {
            pump()
        }
    }

    function pump(): void {
        if (closed || activeJob) return
        const visible = waiting.findIndex((job) => !job[1])
        const [next] = waiting.splice(Math.max(0, visible), 1)
        if (next) void run(next)
    }

    // The active job is in the way of a visible page, or nobody waits for it
    // any more. Most jobs end sooner than a new worker starts, so stop only
    // one that takes longer. Pages of a document take about the same time.
    function yieldWorker(job: PageJob): void {
        const token = activeToken
        function stop() {
            if (activeJob !== job || activeToken !== token || !job[1]) return
            if (!job[2].length) {
                if (job[0]) inFlight.delete(job[0])
            } else if (waiting.some(([, background]) => !background))
                waiting.unshift(job)
            else return
            activeJob = undefined
            activeToken++
            renderer.interrupt()
            queueMicrotask(pump)
        }
        const rest = activeSince + grace - performance.now()
        if (rest <= 0 || (job[5] && renderer.pageTime > grace)) stop()
        else setTimeout(stop, rest)
    }

    function schedule<T>(
        key: string,
        { signal, priority }: PdfPageOptions,
        work: () => Promise<T>,
        cache?: Cache<T>,
        cost?: (value: T) => number,
        clone?: (value: T) => T,
        readOnly = false,
    ): Promise<T> {
        throwIfAborted(signal)
        const hit = cache?.[0](key, readOnly)
        if (hit !== undefined) return Promise.resolve(hit)
        const background = priority === 'background'

        return new Promise<T>((resolve, reject) => {
            let job = key ? inFlight.get(key) : undefined
            const created = !job
            if (!job) {
                const waiters: Waiter<T>[] = []
                function settle(value: T, stored: boolean) {
                    let claimed =
                        clone && (stored || waiters.some((waiter) => waiter[1]))
                    for (const [, ro, res, , cleanup] of waiters.splice(0)) {
                        cleanup()
                        if (!clone || ro) res(value)
                        else if (claimed) res(clone(value))
                        else {
                            claimed = true
                            res(value)
                        }
                    }
                }
                job = [
                    key,
                    background,
                    waiters as Waiter<unknown>[],
                    async () => {
                        const cached = cache?.[0](key, true)
                        if (cached !== undefined)
                            return () => settle(cached, true)
                        const value = await work()
                        return () =>
                            settle(
                                value,
                                Boolean(
                                    cache &&
                                    cost &&
                                    cache[1](key, value, cost(value)),
                                ),
                            )
                    },
                    (reason) => {
                        for (const [, , , rej, cleanup] of waiters.splice(0)) {
                            cleanup()
                            rej(reason)
                        }
                    },
                    cache === frames,
                ]
                if (key) inFlight.set(key, job)
                waiting.push(job)
            } else if (!background) {
                job[1] = false
            }

            const target = job
            function abort(): void {
                const index = target[2].indexOf(waiter)
                if (index === -1) return
                target[2].splice(index, 1)
                // A job that nobody waits for is background work as well. A
                // new request for the same page can still take it over.
                target[1] = target[2].every((item) => item[0])
                if (activeJob === target) {
                    if (target[1]) yieldWorker(target)
                } else if (!target[2].length) {
                    if (target[0]) inFlight.delete(target[0])
                    const pos = waiting.indexOf(target)
                    if (pos !== -1) waiting.splice(pos, 1)
                }
                reject(abortedError(signal?.reason))
            }
            const waiter: Waiter<unknown> = [
                background,
                readOnly,
                resolve as (value: unknown) => void,
                reject,
                () => signal?.removeEventListener('abort', abort),
            ]
            signal?.addEventListener('abort', abort, { once: true })
            target[2].push(waiter)
            if (!activeJob) {
                if (created) queueMicrotask(pump)
            } else if (!target[1] && activeJob[1] && activeJob !== target)
                yieldWorker(activeJob)
        })
    }

    /** Stops the worker and rejects all work. */
    function close(): void {
        closed = true
        if (activeJob) waiting.push(activeJob)
        activeJob = undefined
        activeToken++
        inFlight.clear()
        renderer.close()
        for (const job of waiting) job[4](abortedError(undefined))
        waiting.length = 0
    }

    return { schedule, close }
}
