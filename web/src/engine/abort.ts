// Cancellation for renders (concurrency model): an aborted signal rejects
// at once with `ABORTED`, while the native engine stops at its next page or
// paragraph on its own (see the backends).
import { RentnerPdfError } from './errors.ts'

/** The `ABORTED` error for an abort `reason`; an `ABORTED` reason is kept. */
export const abortedError = (reason: unknown): RentnerPdfError =>
    reason instanceof RentnerPdfError && reason.code === 'ABORTED'
        ? reason
        : new RentnerPdfError('ABORTED', 'the render was aborted', undefined, {
              cause: reason,
          })

/** Throws the `ABORTED` error when `signal` has aborted. */
export function throwIfAborted(signal: AbortSignal | undefined): void {
    if (signal?.aborted === true) throw abortedError(signal.reason)
}

/**
 * Settles like `promise`, but rejects with `ABORTED` as soon as `signal`
 * aborts. The work behind `promise` must stop on its own.
 */
export async function raceAbort<T>(
    promise: Promise<T>,
    signal: AbortSignal | undefined,
): Promise<T> {
    if (signal === undefined) return promise
    if (signal.aborted) {
        // The work stops on its own; its rejection is expected.
        promise.catch(() => undefined)
        throw abortedError(signal.reason)
    }
    let onAbort: (() => void) | undefined
    const aborted = new Promise<never>((_, reject) => {
        onAbort = () => reject(abortedError(signal.reason))
        signal.addEventListener('abort', onAbort, { once: true })
    })
    try {
        return await Promise.race([promise, aborted])
    } finally {
        if (onAbort !== undefined) signal.removeEventListener('abort', onAbort)
    }
}

/** A signal that aborts with `signal` or after `timeoutMs` milliseconds. */
export interface Deadline {
    readonly signal: AbortSignal
    /** Stops the timer and the link to the outer signal. */
    clear(): void
}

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
    const abort = (reason: unknown): void => {
        if (!controller.signal.aborted) controller.abort(reason)
    }
    const onAbort = (): void => abort(signal?.reason)
    if (signal?.aborted === true) abort(signal.reason)
    else signal?.addEventListener('abort', onAbort, { once: true })
    const timer =
        timeoutMs === undefined
            ? undefined
            : setTimeout(() => {
                  abort(
                      new RentnerPdfError(
                          'ABORTED',
                          `${subject} did not finish within ${timeoutMs} ms (timeoutMs)`,
                      ),
                  )
              }, timeoutMs)
    return {
        signal: controller.signal,
        clear: () => {
            if (timer !== undefined) clearTimeout(timer)
            signal?.removeEventListener('abort', onAbort)
        },
    }
}
