// renderMany admits renders up to its execution limit and keeps a bounded
// window of their results in input order.
import { throwIfAborted } from './abort.ts'
import type { EngineLifecycle } from './lifecycle.ts'
import type { RenderInput } from './Types/engine.ts'
import type { BatchOptions, BatchResult } from './Types/render-options.ts'
import type { RenderResult } from './Types/render-result.ts'

type BatchRender = (
    input: RenderInput,
    signal: AbortSignal,
) => Promise<RenderResult>

/** A batch is one engine call. It starts when its first result is requested. */
export async function* renderBatch(
    documents: Iterable<RenderInput> | AsyncIterable<RenderInput>,
    options: BatchOptions,
    threads: number,
    render: BatchRender,
    lifecycle: EngineLifecycle,
): AsyncGenerator<BatchResult, void, undefined> {
    const call = lifecycle.begin(options.signal)
    const { signal } = call
    try {
        const { stopOnError = false } = options
        const concurrency =
            options.concurrency ?? (threads === 0 ? 1 : threads * 2)
        if (!Number.isSafeInteger(concurrency) || concurrency < 1) {
            throw new RangeError(
                `concurrency must be a positive integer; got ${concurrency}`,
            )
        }
        throwIfAborted(signal)
        const asyncInput = Symbol.asyncIterator in documents
        const iterator = asyncInput
            ? documents[Symbol.asyncIterator]()
            : documents[Symbol.iterator]()
        const controller = new AbortController()
        const capacity = Math.min(
            Number.MAX_SAFE_INTEGER,
            concurrency + Math.min(threads, concurrency - 1),
        )
        // Sparse ring: an empty batch allocates no slots even with a large limit.
        const window = new Map<number, Promise<BatchResult>>()
        let resumePull: (() => void) | undefined
        let resumeRead: (() => void) | undefined
        let inFlight = 0
        let ended = false
        let inputDone = false
        let inputError: { error: unknown } | undefined
        const abort = (): void => {
            controller.abort(signal.reason)
            resumeRead?.()
            resumePull?.()
        }

        const start = async (
            input: RenderInput,
            index: number,
        ): Promise<BatchResult> => {
            try {
                return {
                    index,
                    ok: true,
                    ...(await render(input, controller.signal)),
                }
            } catch (error) {
                return { index, ok: false, error }
            } finally {
                inFlight -= 1
                resumePull?.()
            }
        }

        const pump = async (): Promise<void> => {
            let index = 0
            let syncBurst = 0
            try {
                while (!controller.signal.aborted) {
                    if (inFlight >= concurrency || window.size >= capacity) {
                        // oxlint-disable-next-line no-await-in-loop -- wait for execution or reorder space
                        await new Promise<void>((resolve) => {
                            resumePull = resolve
                        })
                        syncBurst = 0
                        continue
                    }
                    // Sync inputs advance immediately.
                    const next = asyncInput
                        ? // oxlint-disable-next-line no-await-in-loop -- async input advances one document at a time
                          await iterator.next()
                        : (iterator as Iterator<RenderInput>).next()
                    if (next.done === true) {
                        inputDone = true
                        break
                    }
                    if (controller.signal.aborted) break
                    inFlight += 1
                    window.set(index % capacity, start(next.value, index))
                    index += 1
                    resumeRead?.()
                    // A very large limit must still give timers and abort
                    // events a chance to run while pulling a sync source.
                    if (!asyncInput && ++syncBurst === 64) {
                        // oxlint-disable-next-line no-await-in-loop -- yield after a burst of immediate reads
                        await new Promise<void>((resolve) => {
                            setTimeout(resolve, 0)
                        })
                        syncBurst = 0
                    }
                }
            } catch (error) {
                inputError = { error }
                inputDone = true
            } finally {
                ended = true
                resumeRead?.()
            }
        }

        const closeInput = async (): Promise<void> => {
            await iterator.return?.()
        }

        let finished = false
        try {
            // Opening the source may have aborted the call.
            throwIfAborted(signal)
            signal.addEventListener('abort', abort, { once: true })
            void pump()
            let head = 0
            for (;;) {
                throwIfAborted(signal)
                const pending = window.get(head)
                if (pending === undefined) {
                    if (ended) break
                    // oxlint-disable-next-line no-await-in-loop -- wait for the next document
                    await new Promise<void>((resolve) => {
                        resumeRead = resolve
                    })
                    continue
                }
                // oxlint-disable-next-line no-await-in-loop -- yield results in input order
                const item = await pending
                throwIfAborted(signal)
                if (!item.ok && stopOnError) throw item.error
                window.delete(head)
                head = (head + 1) % capacity
                resumePull?.()
                yield item
            }
            if (inputError !== undefined) throw inputError.error
            finished = true
        } finally {
            signal.removeEventListener('abort', abort)
            if (!finished) abort()
            await Promise.all(window.values())
            // A pending async read can keep the pump alive after cancellation.
            window.clear()
            if (!inputDone) void closeInput().catch(() => undefined)
        }
    } finally {
        call.end()
    }
}
