// `Engine.renderMany` (concurrency model): documents in, results out in
// input order. At most `concurrency` documents are in progress or waiting
// to be read; the input is read only when one of these slots is free
// (backpressure), and a failed document does not end the batch unless
// `stopOnError` is set. The engine's own threads bound how many documents
// render at once; on WebAssembly they render one after another.
import { throwIfAborted } from './abort.ts'
import type { RenderInput } from './Types/engine.ts'
import type { BatchOptions, BatchResult } from './Types/render-options.ts'
import type { RenderResult } from './Types/render-result.ts'

/** Renders one document of a batch; `signal` cancels it. */
export type BatchRender = (
    input: RenderInput,
    signal: AbortSignal,
) => Promise<RenderResult>

type Documents = Iterable<RenderInput> | AsyncIterable<RenderInput>

/** Wakes the one task that waits, or the next one that will. */
class Wakeup {
    private waiting: (() => void) | undefined
    private pending = false

    notify(): void {
        const resolve = this.waiting
        this.waiting = undefined
        if (resolve === undefined) this.pending = true
        else resolve()
    }

    wait(): Promise<void> {
        if (this.pending) {
            this.pending = false
            return Promise.resolve()
        }
        return new Promise((resolve) => {
            this.waiting = resolve
        })
    }
}

const iteratorOf = (
    documents: Documents,
): Iterator<RenderInput> | AsyncIterator<RenderInput> =>
    Symbol.asyncIterator in documents
        ? documents[Symbol.asyncIterator]()
        : documents[Symbol.iterator]()

const checkConcurrency = (concurrency: number): number => {
    if (!Number.isSafeInteger(concurrency) || concurrency < 1) {
        throw new RangeError(
            `concurrency must be a positive integer; got ${concurrency}`,
        )
    }
    return concurrency
}

/**
 * Renders `documents` with `render`, `defaultConcurrency` at a time unless
 * `options.concurrency` says otherwise. Nothing starts before the first
 * result is requested.
 */
export async function* renderBatch(
    documents: Documents,
    options: BatchOptions,
    defaultConcurrency: number,
    render: BatchRender,
): AsyncGenerator<BatchResult, void, undefined> {
    const { signal, stopOnError = false } = options
    const concurrency = checkConcurrency(
        options.concurrency ?? defaultConcurrency,
    )
    throwIfAborted(signal)
    const controller = new AbortController()
    // Documents in progress or waiting to be read, in input order; their
    // promises never reject.
    const window: Promise<BatchResult>[] = []
    // A document was admitted, the input ended or the batch was aborted.
    const changed = new Wakeup()
    // A slot became free or the batch stops.
    const slot = new Wakeup()
    const onAbort = (): void => {
        controller.abort(signal?.reason)
        changed.notify()
        slot.notify()
    }
    const iterator = iteratorOf(documents)
    let stopped = false
    let ended = false
    let inputDone = false
    let inputError: { readonly error: unknown } | undefined

    const start = async (
        input: RenderInput,
        index: number,
    ): Promise<BatchResult> => {
        try {
            const result = await render(input, controller.signal)
            return { index, ok: true, ...result }
        } catch (error) {
            return { index, ok: false, error }
        }
    }

    const pump = async (): Promise<void> => {
        let index = 0
        try {
            // `stopped` is set by the consumer when the batch ends.
            for (;;) {
                if (stopped) break
                if (window.length >= concurrency) {
                    // oxlint-disable-next-line no-await-in-loop -- admission waits for a free slot (backpressure)
                    await slot.wait()
                    continue
                }
                // oxlint-disable-next-line no-await-in-loop -- the input is read one document at a time, when a slot is free
                const next = await iterator.next()
                if (next.done === true) {
                    inputDone = true
                    break
                }
                if (stopped) break
                window.push(start(next.value, index))
                index += 1
                changed.notify()
            }
        } catch (error) {
            inputError = { error }
            inputDone = true
        } finally {
            ended = true
            changed.notify()
        }
    }

    const closeInput = async (): Promise<void> => {
        await iterator.return?.()
    }

    let finished = false
    try {
        // Opening the input may have failed or aborted the batch.
        throwIfAborted(signal)
        signal?.addEventListener('abort', onAbort, { once: true })
        void pump()
        for (;;) {
            throwIfAborted(signal)
            const head = window[0]
            if (head === undefined) {
                if (ended) break
                // oxlint-disable-next-line no-await-in-loop -- waits for the next document to be admitted
                await changed.wait()
                continue
            }
            // oxlint-disable-next-line no-await-in-loop -- results are yielded in input order
            const item = await head
            void window.shift()
            slot.notify()
            throwIfAborted(signal)
            if (!item.ok && stopOnError) throw item.error
            yield item
        }
        // The input threw after the documents before it were yielded.
        if (inputError !== undefined) throw inputError.error
        finished = true
    } finally {
        stopped = true
        signal?.removeEventListener('abort', onAbort)
        // Cancel what is still in progress (a `break`, an error, an abort)
        // and wait until it has stopped, so no work outlives the batch.
        if (!finished) controller.abort()
        slot.notify()
        await Promise.allSettled(window)
        if (!inputDone) {
            // Closes a generator input; a pending `next()` of an async
            // input finishes first.
            closeInput().catch(() => undefined)
        }
    }
}
