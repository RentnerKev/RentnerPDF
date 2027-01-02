// Render progress (`RenderOptions.onProgress`). Both bindings report the
// stage's number, the page and the page count (-1 while unknown) and the
// fraction; the native binding throttles them in Rust, the WebAssembly
// backend with `throttleProgress`. A reporter turns the numbers into
// `RenderProgress` objects for one render, keeps a throwing callback away
// from the engine and reports `done` itself where an older engine did not.
import type { BackendProgress } from './Types/backend.types.ts'
import type {
    RenderProgress,
    RenderStage,
} from './Types/render-options.types.ts'

const STAGES: readonly RenderStage[] = [
    'read',
    'layout',
    'write',
    'finish',
    'done',
]
const DONE = STAGES.indexOf('done')

/**
 * The shortest time between two updates of one stage, and the time a
 * render runs before its first update; the native binding uses the same.
 */
export const PROGRESS_INTERVAL_MS = 100

/**
 * Passes on the updates the native binding would: none during the first
 * interval after the first report, so a short render only reports `done`;
 * after that a new stage at once and otherwise one update per interval;
 * `done` always. A render that starts again with a dictionary repeats its
 * first updates, which are left out.
 */
export function throttleProgress(
    report: BackendProgress,
    now: () => number = () => performance.now(),
): BackendProgress {
    let started: number | undefined
    let last: { at: number; stage: number; fraction: number } | undefined
    return (stage, page, pages, fraction) => {
        if (stage !== DONE) {
            const at = now()
            started ??= at
            if (at - started < PROGRESS_INTERVAL_MS) return
            if (
                last !== undefined &&
                (fraction < last.fraction ||
                    (last.stage === stage &&
                        at - last.at < PROGRESS_INTERVAL_MS))
            ) {
                return
            }
            last = { at, stage, fraction }
        }
        report(stage, page, pages, fraction)
    }
}

/** One render's `onProgress` callback, as its backend reports to it. */
export interface ProgressReporter {
    /** Passed to the backend. */
    readonly report: BackendProgress
    /**
     * Ends a render that succeeded: throws what the callback threw, and
     * otherwise reports `done` if the engine did not, with `pages` or the
     * page count it reported.
     */
    finish(pages?: number): void
    /** Ends a render that failed: throws what the callback threw, or `error`. */
    fail(error: unknown): never
}

function count(value: number): number | undefined {
    return Number.isSafeInteger(value) && value >= 0 ? value : undefined
}

function update(
    stage: RenderStage,
    page: number | undefined,
    pages: number | undefined,
    fraction: number,
): RenderProgress {
    return Object.freeze({
        stage,
        ...(page === undefined ? {} : { page }),
        ...(pages === undefined ? {} : { pages }),
        fraction: Math.min(Math.max(fraction, 0), 1),
    })
}

/**
 * The reporter of `onProgress`, or `undefined` without one. A callback that
 * throws gets no further updates; the render goes on and `finish` throws
 * its error. Nothing is reported once `signal` aborted the render.
 */
export function progressReporter(
    onProgress: ((progress: RenderProgress) => void) | undefined,
    signal?: AbortSignal,
): ProgressReporter | undefined {
    if (onProgress === undefined) return undefined
    if (typeof onProgress !== 'function') {
        throw new TypeError('onProgress must be a function')
    }
    const callback = onProgress
    let failure: { readonly thrown: unknown } | undefined
    let last: RenderProgress | undefined
    function deliver(progress: RenderProgress): void {
        last = progress
        if (failure !== undefined || signal?.aborted === true) return
        try {
            callback(progress)
        } catch (thrown) {
            failure = { thrown }
        }
    }
    return {
        report: (stage, page, pages, fraction) => {
            const name = STAGES[stage]
            if (
                name === undefined ||
                last?.stage === 'done' ||
                !Number.isFinite(fraction)
            ) {
                return
            }
            deliver(update(name, count(page), count(pages), fraction))
        },
        finish: (pages) => {
            if (failure === undefined && last?.stage !== 'done') {
                const total = pages ?? last?.pages
                deliver(update('done', total, total, 1))
            }
            if (failure !== undefined) throw failure.thrown
        },
        fail: (error) => {
            throw failure === undefined ? error : failure.thrown
        },
    }
}

/**
 * `rendering` with the end of its progress: `done` once it succeeded, and
 * what the callback threw instead of its result or its error.
 */
export function withProgressEnd<T>(
    rendering: Promise<T>,
    reporter: ProgressReporter | undefined,
): Promise<T> {
    return reporter === undefined
        ? rendering
        : rendering.then(
              (result) => {
                  reporter.finish(resultPages(result))
                  return result
              },
              (error: unknown) => reporter.fail(error),
          )
}

/** The page count of a detailed result, for `ProgressReporter.finish`. */
export function resultPages(result: unknown): number | undefined {
    const pages: unknown =
        typeof result === 'object' && result !== null && 'pageCount' in result
            ? result.pageCount
            : undefined
    return typeof pages === 'number' ? pages : undefined
}
