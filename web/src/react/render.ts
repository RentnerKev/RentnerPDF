// `renderToPdf`: React renders the document with `react-dom/static` into the
// `rpdf-*` markup, and the engine parses it in Rust (D-09). The React render
// waits for `use()` and Suspense; every error React reports fails the render,
// including errors that plain server rendering would hide behind a Suspense
// fallback, so no PDF with a "Loading…" text ever ships.
import { createElement, type ErrorInfo, type ReactNode } from 'react'
import { abortedError, deadline, raceAbort } from '../engine/abort.ts'
import { toRentnerPdfError, RentnerPdfError } from '../engine/errors.ts'
import { type EngineInternals, internalsOf } from '../engine/markup.ts'
import { getDefaultEngine } from '../engine/render.ts'
import { toRenderResult } from '../engine/render-result.ts'
import type {
    Backend,
    BackendDebugPath,
    EncodedMarkup,
} from '../engine/Types/backend.ts'
import { pdfBytes } from '../engine/pdf-bytes.ts'
import type { PdfBytes, RenderResult } from '../engine/Types/render-result.ts'
import { RegistryContext, RenderRegistry } from './registry.ts'
import { type Prerendered, prerenderMarkup } from './static.ts'
import type { RenderToPdfOptions } from './Types/render.ts'

/** A React render: the markup, its assets and the registry that collected them. */
export interface RenderedMarkup extends EncodedMarkup {
    readonly registry: RenderRegistry
}

/** Sets `componentStack` on an error object that has none yet. */
const withComponentStack = (error: unknown, stack?: string): unknown => {
    if (stack === undefined || typeof error !== 'object' || error === null) {
        return error
    }
    if (typeof Reflect.get(error, 'componentStack') === 'string') return error
    try {
        Object.defineProperty(error, 'componentStack', {
            value: stack,
            writable: true,
            enumerable: true,
            configurable: true,
        })
    } catch {
        // Frozen errors keep their original properties.
    }
    return error
}

/**
 * Errors in the engine's format (`CODE: message (at path)`) become
 * `RentnerPdfError`s; errors thrown by components stay unchanged. Both keep
 * React's component stack.
 */
const toError = (error: unknown, stack?: string): unknown => {
    const converted = toRentnerPdfError(error)
    const existing =
        typeof error === 'object' && error !== null
            ? Reflect.get(error, 'componentStack')
            : undefined
    return withComponentStack(
        converted,
        stack ?? (typeof existing === 'string' ? existing : undefined),
    )
}

const aborted = abortedError

const checkTimeout = (timeoutMs: number | undefined): void => {
    if (
        timeoutMs !== undefined &&
        !(Number.isFinite(timeoutMs) && timeoutMs >= 0)
    ) {
        throw new RangeError(
            `timeoutMs must be a non-negative number of milliseconds; got ${timeoutMs}`,
        )
    }
}

/**
 * Renders a React element to `rpdf-*` markup. Rejects with the first error
 * React reports (with `componentStack`), with `ABORTED` when `signal` aborts
 * or `timeoutMs` passes, and with `INCOMPLETE_RENDER` when React postponed
 * parts of the tree.
 */
export async function renderToMarkup(
    element: ReactNode,
    { signal, timeoutMs }: RenderToPdfOptions = {},
): Promise<RenderedMarkup> {
    checkTimeout(timeoutMs)
    if (signal?.aborted === true) throw aborted(signal.reason)
    const controller = new AbortController()
    const abort = (reason: unknown): void => {
        if (!controller.signal.aborted) controller.abort(reason)
    }
    const onAbort = (): void => abort(signal?.reason)
    signal?.addEventListener('abort', onAbort, { once: true })
    // A ref'd timer: data that never arrives must fail the render instead of
    // letting Node.js exit with an unsettled promise.
    const timer =
        timeoutMs === undefined
            ? undefined
            : setTimeout(() => {
                  abort(
                      new RentnerPdfError(
                          'ABORTED',
                          `the React render did not finish within ${timeoutMs} ms (timeoutMs)`,
                      ),
                  )
              }, timeoutMs)
    const registry = new RenderRegistry()
    let failure: { readonly error: unknown } | undefined
    const fail = (error: unknown, info?: ErrorInfo): void => {
        failure ??= { error: toError(error, info?.componentStack ?? undefined) }
    }
    try {
        let prerendered: Prerendered
        try {
            prerendered = await prerenderMarkup(
                createElement(
                    RegistryContext.Provider,
                    { value: registry },
                    element,
                ),
                {
                    signal: controller.signal,
                    onError: (error, info) => {
                        fail(error, info)
                    },
                    // React 19.3's `browser()` leaves a fallback for the browser.
                    onBrowserBailout: fail,
                },
            )
        } catch (error) {
            // React 19.0 rejects an aborted render; later versions resolve.
            if (controller.signal.aborted) {
                throw aborted(controller.signal.reason)
            }
            throw failure?.error ?? toError(error)
        }
        if (controller.signal.aborted) throw aborted(controller.signal.reason)
        if (failure !== undefined) throw failure.error
        if (prerendered.postponed) {
            throw new RentnerPdfError(
                'INCOMPLETE_RENDER',
                'React postponed parts of the document; a PDF needs the complete render',
            )
        }
        return { markup: prerendered.markup, ...registry.finish(), registry }
    } finally {
        if (timer !== undefined) clearTimeout(timer)
        signal?.removeEventListener('abort', onAbort)
    }
}

/** Whether `path` lies within the subtree at `prefix`. */
const within = (path: string, prefix: string): boolean =>
    prefix === '' ||
    path === prefix ||
    path.startsWith(`${prefix}.`) ||
    path.startsWith(`${prefix}[`)

/**
 * An engine error with the owner stack of the deepest element along its IR
 * path, when React's development build recorded one.
 */
const engineError = (
    error: unknown,
    rendered: RenderedMarkup,
    backend: Backend,
): unknown => {
    const converted = toRentnerPdfError(error)
    if (
        !(converted instanceof RentnerPdfError) ||
        converted.path === undefined ||
        !rendered.registry.hasStacks
    ) {
        return converted
    }
    let paths: readonly BackendDebugPath[]
    try {
        paths = backend.markupDebugPaths(rendered.markup)
    } catch {
        return converted
    }
    const { path } = converted
    let deepest: BackendDebugPath | undefined
    for (const entry of paths) {
        if (
            within(path, entry.path) &&
            (deepest === undefined || entry.path.length > deepest.path.length)
        ) {
            deepest = entry
        }
    }
    const stack =
        deepest === undefined
            ? undefined
            : rendered.registry.stack(deepest.debug)
    return withComponentStack(converted, stack)
}

/**
 * Runs a whole React path render (React, then the engine) under one
 * signal: `options.signal`, `timeoutMs` and closing the engine cancel
 * either phase. A closed engine refuses the render with `ENGINE_CLOSED`.
 */
const withEngine = async <T>(
    options: RenderToPdfOptions,
    run: (engine: EngineInternals, signal: AbortSignal) => Promise<T>,
): Promise<T> => {
    checkTimeout(options.timeoutMs)
    if (options.signal?.aborted === true) throw aborted(options.signal.reason)
    const engine = internalsOf(options.engine ?? (await getDefaultEngine()))
    const limit = deadline(options.signal, options.timeoutMs)
    try {
        return await engine.lifecycle.run(limit.signal, (signal) =>
            run(engine, signal),
        )
    } finally {
        limit.clear()
    }
}

/**
 * Renders a React element whose root renders a `Document` to PDF bytes.
 * Hooks, context, `use()` and Suspense work as in server rendering; the
 * engine renders off the event loop on the native backend. `signal` and
 * `timeoutMs` cancel the React render and the engine's work alike.
 *
 * ```tsx
 * const pdf = await renderToPdf(<Invoice invoice={loadInvoice(id)} />, {
 *     engine,
 *     timeoutMs: 10_000,
 * })
 * ```
 */
export async function renderToPdf(
    element: ReactNode,
    options: RenderToPdfOptions = {},
): Promise<PdfBytes> {
    return withEngine(options, async ({ backend, lifecycle }, signal) => {
        const rendered = await renderToMarkup(element, { signal })
        try {
            const pdf = lifecycle.track(backend.renderMarkup(rendered, signal))
            return pdfBytes(await raceAbort(pdf, signal))
        } catch (error) {
            throw engineError(error, rendered, backend)
        }
    })
}

/**
 * Renders like {@link renderToPdf} and also returns the page count, the
 * warnings and the wrap diagnostics.
 */
export async function renderToPdfDetailed(
    element: ReactNode,
    options: RenderToPdfOptions = {},
): Promise<RenderResult> {
    return withEngine(options, async ({ backend, lifecycle }, signal) => {
        const rendered = await renderToMarkup(element, { signal })
        try {
            const result = lifecycle.track(
                backend.renderMarkupDetailed(rendered, signal),
            )
            return toRenderResult(await raceAbort(result, signal))
        } catch (error) {
            throw engineError(error, rendered, backend)
        }
    })
}
