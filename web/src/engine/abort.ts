// Cancellation for renders (concurrency model): an aborted signal rejects
// at once with `ABORTED`, while the native engine stops at its next page or
// paragraph on its own (see the backends).
import { RentnerPdfError } from './errors.ts'

/** The `ABORTED` error for an abort `reason`; an `ABORTED` reason is kept. */
export function abortedError(reason: unknown): RentnerPdfError {
    return reason instanceof RentnerPdfError && reason.code === 'ABORTED'
        ? reason
        : new RentnerPdfError('ABORTED', 'the render was aborted', undefined, {
              cause: reason,
          })
}

/** Throws the `ABORTED` error when `signal` has aborted. */
export function throwIfAborted(signal: AbortSignal | undefined): void {
    if (signal?.aborted === true) throw abortedError(signal.reason)
}

/** Observes an abort until the returned cleanup function is called. */
export function subscribeAbort(
    signal: AbortSignal,
    abort: () => void,
): () => void {
    if (signal.aborted) abort()
    else signal.addEventListener('abort', abort, { once: true })
    return () => signal.removeEventListener('abort', abort)
}

/**
 * Settles like `promise`, but rejects with `ABORTED` as soon as `signal`
 * aborts. The work behind `promise` must stop on its own.
 */
export function raceAbort<T>(
    promise: Promise<T>,
    signal: AbortSignal | undefined,
): Promise<T> {
    if (signal === undefined) return promise
    return new Promise<T>((resolve, reject) => {
        const cleanup = subscribeAbort(signal, () =>
            reject(abortedError(signal.reason)),
        )
        void promise.then(
            (value) => {
                cleanup()
                return resolve(value)
            },
            (error: unknown) => {
                cleanup()
                return reject(error)
            },
        )
    })
}

/** A signal that aborts with `signal` or after `timeoutMs` milliseconds. */
interface Deadline {
    readonly signal: AbortSignal
    /** Stops the timer and the link to the outer signal. */
    clear(): void
}

/** Throws a `RangeError` for a `timeoutMs` that is no duration. */
export function checkTimeout(timeoutMs: number | undefined): void {
    if (
        timeoutMs !== undefined &&
        !(Number.isFinite(timeoutMs) && timeoutMs >= 0)
    ) {
        throw new RangeError(
            `timeoutMs must be a non-negative number of milliseconds; got ${timeoutMs}`,
        )
    }
}

/** The longest delay setTimeout holds: 2^31 - 1 ms, about 24.8 days. */
const maxDelayMs = 2_147_483_647

/**
 * Links an optional outer `signal` and an optional timeout into one signal.
 * The timer is ref'd: a render that never finishes fails instead of
 * letting the process exit with an unsettled promise.
 */
export function deadline(
    signal: AbortSignal | undefined,
    timeoutMs: number | undefined,
    subject = 'the render',
): Deadline | undefined {
    if (signal === undefined && timeoutMs === undefined) return undefined
    const controller = new AbortController()
    function abort(reason: unknown): void {
        if (!controller.signal.aborted) controller.abort(reason)
    }
    const cleanup =
        signal === undefined
            ? undefined
            : subscribeAbort(signal, () => abort(signal.reason))
    let timer: ReturnType<typeof setTimeout> | undefined
    // setTimeout waits no longer than maxDelayMs: Node and Bun run a longer
    // delay after 1 ms, browsers wrap it around. So longer timeouts wait in
    // steps.
    function wait(remainingMs: number): void {
        timer = setTimeout(
            () => {
                if (remainingMs > maxDelayMs) {
                    wait(remainingMs - maxDelayMs)
                    return
                }
                abort(
                    new RentnerPdfError(
                        'ABORTED',
                        `${subject} did not finish within ${timeoutMs} ms (timeoutMs)`,
                    ),
                )
            },
            Math.min(remainingMs, maxDelayMs),
        )
    }
    if (timeoutMs !== undefined) wait(timeoutMs)
    return {
        signal: controller.signal,
        clear: () => {
            if (timer !== undefined) clearTimeout(timer)
            cleanup?.()
        },
    }
}
