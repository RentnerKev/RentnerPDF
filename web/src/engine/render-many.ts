// renderMany bounds active renders and unread results together and yields
// results in input order.
import { throwIfAborted } from './abort.ts'
import { backendEncryption } from './encryption.ts'
import type { EngineLifecycle } from './lifecycle.ts'
import { optionWarnings } from './option-names.ts'
import { withWarnings } from './render-result.ts'
import type { BackendEncryption } from './Types/backend.types.ts'
import type { RenderInput } from './Types/engine.types.ts'
import type {
    BatchOptions,
    BatchResult,
    RenderProgress,
} from './Types/render-options.types.ts'
import type { RenderResult } from './Types/render-result.types.ts'
import type { WarningReporter } from './Types/warning-reporter.types.ts'

type BatchRender = (
    input: RenderInput,
    signal: AbortSignal,
    onProgress: ((progress: RenderProgress) => void) | undefined,
    encryption: BackendEncryption | undefined,
) => Promise<RenderResult>

/** A batch is one engine call. It starts when its first result is requested. */
export async function* renderBatch(
    documents: Iterable<RenderInput> | AsyncIterable<RenderInput>,
    options: BatchOptions,
    threads: number,
    render: BatchRender,
    lifecycle: EngineLifecycle,
    report: WarningReporter,
): AsyncGenerator<BatchResult, void, undefined> {
    const call = lifecycle.begin(options.signal)
    const { signal } = call
    try {
        const { stopOnError = false, onProgress, onWarning } = options
        const unknown = optionWarnings('renderMany()', options)
        if (onProgress !== undefined && typeof onProgress !== 'function') {
            throw new TypeError('onProgress must be a function')
        }
        if (onWarning !== undefined && typeof onWarning !== 'function') {
            throw new TypeError('onWarning must be a function')
        }
        function reporterOf(index: number) {
            return report(
                onWarning && ((warning) => onWarning({ ...warning, index })),
                true,
            )
        }
        const concurrency =
            options.concurrency ?? (threads === 0 ? 1 : threads * 2)
        if (!Number.isSafeInteger(concurrency) || concurrency < 1) {
            throw new RangeError(
                `concurrency must be a positive integer; got ${concurrency}`,
            )
        }
        const encryption = backendEncryption(options.encryption)
        // The options are the same for all: the callback hears of them once,
        // and the first result that is read has their warnings.
        reporterOf(0)?.(unknown)
        let unread = unknown
        throwIfAborted(signal)
        const asyncInput = Symbol.asyncIterator in documents
        const iterator = asyncInput
            ? documents[Symbol.asyncIterator]()
            : documents[Symbol.iterator]()
        const controller = new AbortController()
        // Sparse ring: an empty batch allocates no slots even with a large limit.
        const window = new Map<number, Promise<BatchResult>>()
        let resumePull: (() => void) | undefined
        let resumeRead: (() => void) | undefined
        let ended = false
        let inputDone = false
        let inputError: { error: unknown } | undefined
        function abort(): void {
            controller.abort(signal.reason)
            resumeRead?.()
            resumePull?.()
        }

        async function start(
            input: RenderInput,
            index: number,
        ): Promise<BatchResult> {
            try {
                const rendered = await render(
                    input,
                    controller.signal,
                    onProgress &&
                        ((progress) => {
                            onProgress(Object.freeze({ ...progress, index }))
                        }),
                    encryption,
                )
                reporterOf(index)?.(rendered.warnings)
                return { index, ok: true, ...rendered }
            } catch (error) {
                return { index, ok: false, error }
            }
        }

        async function pump(): Promise<void> {
            let index = 0
            let syncBurst = 0
            try {
                while (!controller.signal.aborted) {
                    if (window.size >= concurrency) {
                        // eslint-disable-next-line no-await-in-loop -- wait for a result to be read
                        await new Promise<void>((resolve) => {
                            resumePull = resolve
                        })
                        syncBurst = 0
                        continue
                    }
                    // Sync inputs advance immediately.
                    const next = asyncInput
                        ? // eslint-disable-next-line no-await-in-loop -- async input advances one document at a time
                          await iterator.next()
                        : (iterator as Iterator<RenderInput>).next()
                    if (next.done === true) {
                        inputDone = true
                        break
                    }
                    if (controller.signal.aborted) break
                    window.set(index % concurrency, start(next.value, index))
                    index += 1
                    resumeRead?.()
                    // A very large limit must still give timers and abort
                    // events a chance to run while pulling a sync source.
                    if (!asyncInput && ++syncBurst === 64) {
                        // eslint-disable-next-line no-await-in-loop -- yield after a burst of immediate reads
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

        async function closeInput(): Promise<void> {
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
                    // eslint-disable-next-line no-await-in-loop -- wait for the next document
                    await new Promise<void>((resolve) => {
                        resumeRead = resolve
                    })
                    continue
                }
                // eslint-disable-next-line no-await-in-loop -- yield results in input order
                const item = await pending
                throwIfAborted(signal)
                if (!item.ok && stopOnError) throw item.error
                window.delete(head)
                head = (head + 1) % concurrency
                resumePull?.()
                if (item.ok) {
                    const result = withWarnings(item, unread)
                    unread = []
                    yield { ...item, ...result }
                } else yield item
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
