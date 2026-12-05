// The engine lifecycle (05 – API, "Engine lifecycle"): `close()` ends an
// engine of `createEngine` or `createWorkerEngine`. From then on every call
// fails with `ENGINE_CLOSED`; renders still in progress (evaluating their
// components, queued or rendering) are cancelled and reject with `ABORTED`,
// whose `cause` is the `ENGINE_CLOSED` error; and the backend is released
// once the work it was given has stopped. The React path goes through the
// same lifecycle as the engine it renders with.
import { RentnerPdfError } from './errors.ts'

/**
 * `Symbol.dispose` and `Symbol.asyncDispose`, or the registered symbols
 * Babel's `using` support falls back to in runtimes without them (some
 * browsers that run the worker engine).
 */
export const DISPOSE: typeof Symbol.dispose =
    Symbol.dispose ?? (Symbol.for('Symbol.dispose') as typeof Symbol.dispose)
export const ASYNC_DISPOSE: typeof Symbol.asyncDispose =
    Symbol.asyncDispose ??
    (Symbol.for('Symbol.asyncDispose') as typeof Symbol.asyncDispose)

const closedError = (message: string): RentnerPdfError =>
    new RentnerPdfError('ENGINE_CLOSED', message)

/** One call of an engine that `close()` cancels. */
export interface EngineCall {
    /** Aborts with the caller's signal, or when the engine closes. */
    readonly signal: AbortSignal
    /** Ends the call; its signal no longer follows the caller's. */
    end(): void
}

export class EngineLifecycle {
    #closed = false
    #closing: Promise<void> | undefined
    readonly #closeController = new AbortController()
    readonly #calls = new Set<AbortController>()
    readonly #work = new Set<Promise<unknown>>()

    /** Whether `close()` was called. */
    get closed(): boolean {
        return this.#closed
    }

    /** The shared signal of calls with no caller signal. */
    get closeSignal(): AbortSignal {
        return this.#closeController.signal
    }

    /** Throws `ENGINE_CLOSED` once `close()` was called. */
    assertOpen(): void {
        if (this.#closed) {
            throw closedError('the engine is closed; create a new engine')
        }
    }

    /**
     * Starts a call: throws `ENGINE_CLOSED` after `close()`, else returns a
     * signal that aborts with `signal` or when the engine closes.
     */
    begin(signal: AbortSignal | undefined): EngineCall {
        this.assertOpen()
        if (signal === undefined) {
            return { signal: this.closeSignal, end: () => undefined }
        }
        const controller = new AbortController()
        const onAbort = (): void => controller.abort(signal.reason)
        if (signal.aborted) controller.abort(signal.reason)
        else signal.addEventListener('abort', onAbort, { once: true })
        this.#calls.add(controller)
        return {
            signal: controller.signal,
            end: () => {
                this.#calls.delete(controller)
                signal.removeEventListener('abort', onAbort)
            },
        }
    }

    /** Runs `call` as one call of the engine (see {@link begin}). */
    async run<T>(
        signal: AbortSignal | undefined,
        call: (signal: AbortSignal) => Promise<T>,
    ): Promise<T> {
        if (signal === undefined) {
            this.assertOpen()
            return call(this.closeSignal)
        }
        const current = this.begin(signal)
        try {
            return await call(current.signal)
        } finally {
            current.end()
        }
    }

    /**
     * Records work handed to the backend; `close()` releases the backend
     * only after all of it has settled.
     */
    track<T>(work: Promise<T>): Promise<T> {
        this.#work.add(work)
        const settled = (): void => {
            this.#work.delete(work)
        }
        work.then(settled, settled)
        return work
    }

    /**
     * Closes the engine: refuses new calls, cancels the calls in progress,
     * waits for the backend's work to stop and then calls `release`. Later
     * calls return the same promise.
     */
    close(release: () => void): Promise<void> {
        if (this.#closing !== undefined) return this.#closing
        this.#closed = true
        // Publish the promise before notifying listeners that may call close().
        this.#closing = Promise.resolve().then(() => this.#release(release))
        const reason = closedError('the engine was closed while the call ran')
        this.#closeController.abort(reason)
        for (const controller of this.#calls) {
            controller.abort(reason)
        }
        this.#calls.clear()
        return this.#closing
    }

    async #release(release: () => void): Promise<void> {
        await Promise.allSettled(this.#work)
        try {
            release()
        } catch {
            // The backends release without throwing; should one fail, its
            // engine is unusable all the same and there is nothing left to
            // retry, so `close()` still resolves.
        }
    }
}
