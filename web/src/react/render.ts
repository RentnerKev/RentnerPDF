// `renderToPdf`: React renders the document with `react-dom/static` into the
// `rpdf-*` markup, and the engine parses it in Rust (D-09). The React render
// waits for `use()` and Suspense; every error React reports fails the render,
// including errors that plain server rendering would hide behind a Suspense
// fallback, so no PDF with a "Loading…" text ever ships.
import { createElement, type ErrorInfo, type ReactNode } from 'react'
import {
    checkTimeout,
    deadline,
    raceAbort,
    throwIfAborted,
} from '../engine/abort.ts'
import { arrayBufferBytes } from '../engine/array-buffer-bytes.ts'
import {
    backendEncryption,
    beforeEncryption,
    encryptResult,
} from '../engine/encryption.ts'
import {
    defineComponentStack,
    toRentnerPdfError,
    RentnerPdfError,
} from '../engine/errors.ts'
import { internalsOf } from '../engine/markup.ts'
import type { EngineInternals } from '../engine/Types/markup.types.ts'
import { defaultEngine } from '../engine/render.ts'
import { localPreview } from '../engine/preview.ts'
import { progressReporter, withProgressEnd } from '../engine/progress.ts'
import { optionWarnings } from '../engine/option-names.ts'
import type { UnknownElement } from '../components/Types/unknown-properties.types.ts'
import { propertyWarnings } from '../engine/property-warnings.ts'
import { toRenderResult } from '../engine/render-result.ts'
import type {
    Backend,
    BackendDebugPath,
    BackendEncryption,
    BackendProgress,
    EncodedMarkup,
} from '../engine/Types/backend.types.ts'
import type {
    PdfBytes,
    RenderResult,
    RenderWarning,
} from '../engine/Types/render-result.types.ts'
import { RegistryContext, RenderRegistry } from './registry.ts'
import { prerenderMarkup } from './static.ts'
import type {
    Prerendered,
    RenderToPdfOptions,
    RenderToPreviewOptions,
} from './Types/render.types.ts'

/** A React render: the markup, its assets and the registry that collected them. */
interface RenderedMarkup extends EncodedMarkup {
    readonly registry: RenderRegistry
}

/** What a render has from its options. */
interface RenderSettings {
    readonly encryption: BackendEncryption | undefined
    /** The warnings about options that do not exist. */
    readonly unknownOptions: readonly RenderWarning[]
    /** What a live preview asks for. */
    readonly previewRequest?: string
}

/** Sets `componentStack` on an error object that has none yet. */
function withComponentStack(error: unknown, stack?: string): unknown {
    if (stack === undefined || typeof error !== 'object' || error === null) {
        return error
    }
    if (typeof Reflect.get(error, 'componentStack') === 'string') return error
    defineComponentStack(error, stack)
    return error
}

/**
 * Engine errors (with engine error data) become `RentnerPdfError`s; errors
 * thrown by components stay unchanged. Both keep React's component stack.
 */
function toError(error: unknown, stack?: string): unknown {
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

/**
 * Renders a React element to `rpdf-*` markup. Rejects with the first error
 * React reports (with `componentStack`), with `ABORTED` when `signal` aborts
 * or `timeoutMs` passes, and with `INCOMPLETE_RENDER` when React postponed
 * parts of the tree.
 */
export async function renderToMarkup(
    element: ReactNode,
    { signal, timeoutMs, debugLayout }: RenderToPdfOptions = {},
): Promise<RenderedMarkup> {
    checkTimeout(timeoutMs)
    throwIfAborted(signal)
    const limit = deadline(signal, timeoutMs, 'the React render')
    try {
        return await renderMarkup(
            element,
            limit?.signal,
            undefined,
            debugLayout,
        )
    } finally {
        limit?.clear()
    }
}

/**
 * Renders the markup; a document with `eInvoice` waits for the full
 * validation of its XML, with `validate` if the engine has it.
 */
async function renderMarkup(
    element: ReactNode,
    signal: AbortSignal | undefined,
    validate?: EngineInternals['validate'],
    debugLayout?: boolean,
    encrypted?: boolean,
): Promise<RenderedMarkup> {
    throwIfAborted(signal)
    const registry = new RenderRegistry(
        validate,
        signal,
        debugLayout,
        encrypted,
    )
    let failure: { readonly error: unknown } | undefined
    function fail(error: unknown, info?: ErrorInfo): void {
        failure ??= { error: toError(error, info?.componentStack ?? undefined) }
    }
    let prerendered: Prerendered
    try {
        prerendered = await prerenderMarkup(
            createElement(
                RegistryContext.Provider,
                { value: registry },
                element,
            ),
            {
                ...(signal === undefined ? {} : { signal }),
                onError: (error, info) => {
                    fail(error, info)
                },
                // React 19.3's `browser()` leaves a fallback for the browser.
                onBrowserBailout: fail,
            },
        )
    } catch (error) {
        // React 19.0 rejects an aborted render; later versions resolve.
        throwIfAborted(signal)
        throw failure?.error ?? toError(error)
    }
    throwIfAborted(signal)
    if (failure !== undefined) throw failure.error
    if (prerendered.postponed) {
        throw new RentnerPdfError(
            'INCOMPLETE_RENDER',
            'React postponed parts of the document; a PDF needs the complete render',
        )
    }
    return { markup: prerendered.markup, ...registry.finish(), registry }
}

/** The warnings for the unknown properties of the rendered elements. */
function unknownPropertyWarnings(
    { markup, registry }: RenderedMarkup,
    backend: Backend,
): RenderWarning[] {
    if (registry.unknown.size === 0) return []
    const elements: UnknownElement[] = []
    for (const { debug, path } of backend.markupDebugPaths(markup)) {
        const unknown = registry.unknown.get(debug)
        if (unknown !== undefined) elements.push({ ...unknown, path })
    }
    return propertyWarnings(elements)
}

/** Whether `path` lies within the subtree at `prefix`. */
function within(path: string, prefix: string): boolean {
    return (
        prefix === '' ||
        path === prefix ||
        path.startsWith(`${prefix}.`) ||
        path.startsWith(`${prefix}[`)
    )
}

/**
 * An engine error with the owner stack of the deepest element along its IR
 * path, when React's development build recorded one.
 */
function engineError(
    error: unknown,
    rendered: RenderedMarkup,
    backend: Backend,
): unknown {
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
async function withEngine<T>(
    renderer: 'renderToPdf()' | 'renderToPreview()',
    element: ReactNode,
    options: RenderToPdfOptions,
    run: (
        engine: EngineInternals,
        signal: AbortSignal,
        rendered: RenderedMarkup,
        settings: RenderSettings,
    ) => Promise<T>,
): Promise<T> {
    const unknownOptions = optionWarnings(renderer, options)
    const encryption = backendEncryption(options.encryption)
    checkTimeout(options.timeoutMs)
    throwIfAborted(options.signal)
    const limit = deadline(options.signal, options.timeoutMs)
    try {
        const engine = internalsOf(
            options.engine ?? (await defaultEngine(limit?.signal)),
        )
        return await engine.lifecycle.run(limit?.signal, async (signal) => {
            // Older React versions may leave a listener on the prerender signal.
            const prerender =
                signal === engine.lifecycle.closeSignal
                    ? deadline(signal, undefined)
                    : undefined
            let rendered: RenderedMarkup
            try {
                rendered = await renderMarkup(
                    element,
                    prerender?.signal ?? signal,
                    engine.validate,
                    options.debugLayout ?? engine.debugLayout,
                    encryption !== undefined,
                )
            } finally {
                prerender?.clear()
            }
            throwIfAborted(signal)
            return run(engine, signal, rendered, {
                encryption,
                unknownOptions,
            })
        })
    } finally {
        limit?.clear()
    }
}

/** Runs `render` on the engine; its errors get the element's owner stack. */
async function runMarkup<T>(
    { backend, lifecycle }: EngineInternals,
    { onProgress }: RenderToPdfOptions,
    signal: AbortSignal,
    rendered: RenderedMarkup,
    render: (progress: BackendProgress | undefined) => Promise<T>,
): Promise<T> {
    const reporter = progressReporter(onProgress, signal)
    try {
        // A callback that threw fails the render with its error.
        const work = withProgressEnd(
            lifecycle.track(render(reporter?.report)),
            reporter,
        )
        const result =
            signal === lifecycle.closeSignal
                ? await work
                : await raceAbort(work, signal)
        throwIfAborted(signal)
        return result
    } catch (error) {
        throwIfAborted(signal)
        throw engineError(error, rendered, backend)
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
    return withEngine(
        'renderToPdf()',
        element,
        options,
        async (engine, signal, rendered, settings) => {
            const listener = engine.report(options.onWarning)
            if (listener === undefined && settings.encryption === undefined) {
                const pdf = await runMarkup(
                    engine,
                    options,
                    signal,
                    rendered,
                    (progress) =>
                        engine.backend.renderMarkup(rendered, signal, progress),
                )
                return arrayBufferBytes(pdf)
            }
            const { pdf, warnings } = await runDetailed(
                engine,
                options,
                signal,
                rendered,
                settings,
            )
            listener?.(warnings)
            return pdf
        },
    )
}

/** Renders the markup and reads the result with its warnings. */
async function runDetailed(
    engine: EngineInternals,
    options: RenderToPdfOptions,
    signal: AbortSignal,
    rendered: RenderedMarkup,
    { encryption, unknownOptions, previewRequest }: RenderSettings,
): Promise<RenderResult> {
    const { backend } = engine
    const result = await runMarkup(
        engine,
        options,
        signal,
        rendered,
        (progress) => {
            if (previewRequest !== undefined)
                return backend.renderMarkupPreview(
                    rendered,
                    previewRequest,
                    signal,
                    progress,
                )
            if (encryption === undefined)
                return backend.renderMarkupDetailed(rendered, signal, progress)
            return encryptResult(
                backend.renderMarkupDetailed(
                    rendered,
                    signal,
                    beforeEncryption(progress),
                ),
                backend,
                encryption,
                signal,
            )
        },
    )
    return toRenderResult(result, [
        ...unknownOptions,
        ...unknownPropertyWarnings(rendered, backend),
    ])
}

/**
 * Renders like {@link renderToPdf} and also returns the page count, the
 * warnings and the wrap diagnostics.
 */
export async function renderToPdfDetailed(
    element: ReactNode,
    options: RenderToPdfOptions = {},
): Promise<RenderResult> {
    return withEngine(
        'renderToPdf()',
        element,
        options,
        async (engine, signal, rendered, settings) => {
            const listener = engine.report(options.onWarning, true)
            const result = await runDetailed(
                engine,
                options,
                signal,
                rendered,
                settings,
            )
            listener?.(result.warnings)
            return result
        },
    )
}

/**
 * Renders what `PdfPreview` shows while a document is edited, like
 * {@link renderToPdf}: the changed pages in a compact form the browser draws
 * on a canvas, or the PDF where it has to. Return the bytes from the route
 * that the component's `render` function calls.
 *
 * ```tsx
 * const preview = await renderToPreview(<Invoice {...draft} />, {
 *     engine,
 *     request,
 * })
 * return new Response(preview)
 * ```
 *
 * @experimental Exempt from SemVer in 1.x until promoted, like `PdfPreview`.
 */
export async function renderToPreview(
    element: ReactNode,
    options: RenderToPreviewOptions = {},
): Promise<PdfBytes> {
    const { request = '' } = options
    return withEngine(
        'renderToPreview()',
        element,
        options,
        async (engine, signal, rendered, settings) => {
            const listener = engine.report(options.onWarning)
            const { pdf, warnings } = await runDetailed(
                engine,
                options,
                signal,
                rendered,
                { ...settings, previewRequest: request },
            )
            listener?.(warnings)
            return localPreview(pdf)
        },
    )
}
