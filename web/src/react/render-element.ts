// Documents of React components: React renders them to the `rpdf-*` markup,
// and the engine parses it in Rust (D-09). The React render waits for `use()`
// and Suspense; every error React reports fails the render, including errors
// that plain server rendering would hide behind a Suspense fallback, so no PDF
// with a "Loading…" text ever ships. The caller brings what renders React and
// the engine: `render.ts` those of a server, `browser-render.ts` those of a page.
import { createElement, type ErrorInfo, type ReactNode } from 'react'
import {
    checkTimeout,
    deadline,
    raceAbort,
    throwIfAborted,
} from '../engine/abort.ts'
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
import { localPreview } from '../engine/preview.ts'
import { progressReporter, withProgressEnd } from '../engine/progress.ts'
import { optionWarnings } from '../engine/option-names.ts'
import type { UnknownElement } from '../components/Types/unknown-properties.types.ts'
import { propertyWarnings } from '../engine/property-warnings.ts'
import { toRenderResult } from '../engine/render-result.ts'
import type {
    BackendDebugPath,
    BackendEncryption,
    BackendProgress,
} from '../engine/Types/backend.types.ts'
import type {
    EngineInternals,
    MarkupBackend,
} from '../engine/Types/markup.types.ts'
import type { OptionTaker } from '../engine/Types/option-names.types.ts'
import type {
    PdfBytes,
    RenderResult,
    RenderWarning,
} from '../engine/Types/render-result.types.ts'
import { RegistryContext, RenderRegistry } from './registry.ts'
import type {
    ElementRenderer,
    Prerendered,
    RenderedMarkup,
    RenderToPdfOptions,
    RenderToPreviewOptions,
} from './Types/render.types.ts'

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
export async function renderElementMarkup(
    element: ReactNode,
    renderer: Omit<ElementRenderer, 'open'>,
    { signal, timeoutMs, debugLayout }: RenderToPdfOptions = {},
): Promise<RenderedMarkup> {
    checkTimeout(timeoutMs)
    throwIfAborted(signal)
    const limit = deadline(signal, timeoutMs, 'the React render')
    try {
        return await renderMarkup(
            element,
            renderer,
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
    { prerender }: Omit<ElementRenderer, 'open'>,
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
        prerendered = await prerender(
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
                // React writes a Suspense boundary above this size behind the
                // rest, for a page that shows its fallback meanwhile.
                progressiveChunkSize: Infinity,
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

/** The paths of the elements; a worker may be busy, so `signal` ends the wait. */
async function debugPaths(
    markup: Uint8Array,
    backend: MarkupBackend,
    signal: AbortSignal,
): Promise<readonly BackendDebugPath[]> {
    return raceAbort(
        Promise.resolve(backend.markupDebugPaths(markup, signal)),
        signal,
    )
}

/** The warnings for the unknown properties of the rendered elements. */
async function unknownPropertyWarnings(
    { markup, registry }: RenderedMarkup,
    backend: MarkupBackend,
    signal: AbortSignal,
): Promise<RenderWarning[]> {
    if (registry.unknown.size === 0) return []
    const elements: UnknownElement[] = []
    for (const { debug, path } of await debugPaths(markup, backend, signal)) {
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
async function engineError(
    error: unknown,
    rendered: RenderedMarkup,
    backend: MarkupBackend,
    signal: AbortSignal,
): Promise<unknown> {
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
        paths = await debugPaths(rendered.markup, backend, signal)
    } catch {
        throwIfAborted(signal)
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
export async function withElement<T>(
    taker: OptionTaker,
    element: ReactNode,
    options: RenderToPdfOptions,
    renderer: ElementRenderer,
    run: (
        engine: EngineInternals,
        signal: AbortSignal,
        rendered: RenderedMarkup,
        settings: RenderSettings,
    ) => Promise<T>,
): Promise<T> {
    const unknownOptions = optionWarnings(taker, options)
    const encryption = backendEncryption(options.encryption)
    checkTimeout(options.timeoutMs)
    throwIfAborted(options.signal)
    const limit = deadline(options.signal, options.timeoutMs)
    try {
        const engine = await renderer.open(limit?.signal)
        return await engine.lifecycle.run(limit?.signal, async (signal) => {
            // Older React versions may leave a listener on the prerender signal.
            const ownLimit =
                signal === engine.lifecycle.closeSignal
                    ? deadline(signal, undefined)
                    : undefined
            let rendered: RenderedMarkup
            try {
                rendered = await renderMarkup(
                    element,
                    renderer,
                    ownLimit?.signal ?? signal,
                    engine.validate,
                    options.debugLayout ?? engine.debugLayout,
                    encryption !== undefined,
                )
            } finally {
                ownLimit?.clear()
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
export async function runMarkup<T>(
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
        throw await engineError(error, rendered, backend, signal)
    }
}

/** Renders the markup and reads the result with its warnings. */
export async function runDetailed(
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
        ...(await unknownPropertyWarnings(rendered, backend, signal)),
    ])
}

/** The PDF of `element` with the page count, the warnings and diagnostics. */
export function renderElementDetailed(
    element: ReactNode,
    options: RenderToPdfOptions,
    renderer: ElementRenderer,
): Promise<RenderResult> {
    return withElement(
        'renderToPdf()',
        element,
        options,
        renderer,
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

/** What a live preview of `element` shows for `options.request`. */
export function renderElementPreview(
    element: ReactNode,
    options: RenderToPreviewOptions,
    renderer: ElementRenderer,
): Promise<PdfBytes> {
    const { request = '' } = options
    return withElement(
        'renderToPreview()',
        element,
        options,
        renderer,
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
