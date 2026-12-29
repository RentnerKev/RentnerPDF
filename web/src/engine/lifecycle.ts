// The engine lifecycle (05 – API, "Engine lifecycle"): `close()` ends an
// engine of `createEngine` or `createWorkerEngine`. From then on every call
// fails with `ENGINE_CLOSED`; renders still in progress (evaluating their
// components, queued or rendering) are cancelled and reject with `ABORTED`,
// whose `cause` is the `ENGINE_CLOSED` error; and the backend is released
// once the work it was given has stopped. The React path goes through the
// same lifecycle as the engine it renders with.
import { subscribeAbort } from './abort.ts'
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

function closedError(message: string): RentnerPdfError {
    return new RentnerPdfError('ENGINE_CLOSED', message)
}
function noop(): void {
    return undefined
}

/** One call of an engine that `close()` cancels. */
interface EngineCall {
    /** Aborts with the caller's signal, or when the engine closes. */
    readonly signal: AbortSignal
    /** Ends the call; its signal no longer follows the caller's. */
    end(): void
}

/**
 * Ends `call` once `work` has settled. It waits here, because `run()` would
 * keep its callback, and with it the input, in memory until then.
 */
async function endAfter<T>(work: Promise<T>, call: EngineCall): Promise<T> {
    try {
        return await work
    } finally {
        call.end()
    }
}

export class EngineLifecycle {
    #closing: Promise<void> | undefined
    readonly #closeController = new AbortController()
    /** The shared signal of calls with no caller signal. */
    readonly closeSignal: AbortSignal = this.#closeController.signal
    // Count in-flight backend promises instead of storing them in a Set:
    // an old-space collection referencing settled PDF promises keeps their
    // backing buffers alive across minor GCs until a full mark-compact.
    #active = 0
    #drained: (() => void) | undefined
    readonly #onSettled = (): void => {
        if (--this.#active === 0) {
            this.#drained?.()
            this.#drained = undefined
        }
    }

    /** Throws `ENGINE_CLOSED` once `close()` was called. */
    assertOpen(): void {
        if (this.#closing !== undefined) {
            throw closedError('the engine is closed; create a new engine')
        }
    }

    /**
     * Starts a call: throws `ENGINE_CLOSED` after `close()`, else returns a
     * signal that aborts with `signal` or when the engine closes.
     */
    begin(signal: AbortSignal | undefined): EngineCall {
        this.assertOpen()
        if (signal === undefined) return { signal: this.closeSignal, end: noop }
        const controller = new AbortController()
        const close = this.closeSignal
        function onAbort(): void {
            controller.abort(signal?.aborted ? signal.reason : close.reason)
        }
        const endSignal = subscribeAbort(signal, onAbort)
        const endClose = subscribeAbort(close, onAbort)
        return {
            signal: controller.signal,
            end: () => {
                endSignal()
                endClose()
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
        return endAfter(call(current.signal), current)
    }

    /**
     * Records work handed to the backend; `close()` releases the backend
     * only after all of it has settled.
     */
    track<T>(work: Promise<T>): Promise<T> {
        this.#active += 1
        work.then(this.#onSettled, this.#onSettled)
        return work
    }

    /**
     * Closes the engine: refuses new calls, cancels the calls in progress,
     * waits for the backend's work to stop and then calls `release`. Later
     * calls return the same promise.
     */
    close(release: () => void): Promise<void> {
        if (this.#closing !== undefined) return this.#closing
        // Publish the promise before notifying listeners that may call close().
        const drained =
            this.#active === 0
                ? Promise.resolve()
                : new Promise<void>((resolve) => {
                      this.#drained = resolve
                  })
        this.#closing = drained.then(release).catch(() => undefined)
        this.#closeController.abort(
            closedError('the engine was closed while the call ran'),
        )
        return this.#closing
    }
}
