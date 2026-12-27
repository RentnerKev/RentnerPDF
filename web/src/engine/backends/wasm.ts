import { assertIrVersion } from '../../ir/version.ts'
import type { EngineOptions } from '../../wasm/abi.ts'
import type {
    RegisteredFont,
    WasmBinding,
    WasmEngine,
    WasmValues,
} from '../../wasm/Types/binding.types.ts'
import { engineError, errorMessage, withEngineErrorData } from '../errors.ts'
import { throttleProgress } from '../progress.ts'
import type {
    Backend,
    BackendDebugPath,
    BackendOptions,
    BackendProgress,
    BackendRenderResult,
    EncodedDocument,
} from '../Types/backend.types.ts'

/** A same-IR override from before the typed value boundary. */
interface LegacyBinding {
    readonly Engine: {
        new (options: EngineOptions): WasmEngine & {
            registerDefaultFont(font: Uint8Array): void
        }
        withFonts?(
            options: EngineOptions,
            fonts: readonly RegisteredFont[],
        ): WasmEngine
    }
    markupDebugPaths(markup: Uint8Array): BackendDebugPath[]
}

/**
 * How often each loaded module was instantiated again, keyed by its
 * reset function. The engines of a realm share one instance, so a
 * reset after a trap in one engine retires the engines of all of them.
 */
const restarts = new WeakMap<() => void, number>()

/** The reset function of the glue; builds without it cannot recover. */
function resetOf(binding: WasmBinding): (() => void) | undefined {
    // eslint-disable-next-line no-underscore-dangle -- same-IR legacy glue
    return binding.resetWasm ?? binding.__wbg_reset_state
}

function restartsOf(binding: WasmBinding): number {
    const reset = resetOf(binding)
    return reset === undefined ? 0 : (restarts.get(reset) ?? 0)
}

/**
 * Instantiates the module again after `trap` and returns why that failed,
 * or `undefined`. Engines of the old instance must never be called or
 * freed afterwards: their pointers refer to its memory.
 */
function resetModule(binding: WasmBinding, trap: Error): unknown {
    const reset = resetOf(binding)
    if (reset === undefined) return trap
    try {
        reset()
    } catch (error) {
        return error
    }
    restarts.set(reset, restartsOf(binding) + 1)
    return undefined
}

/** A preview with its report, which the glue of builds before 1.4 lacks. */
function previewResult(
    result: BackendRenderResult | Uint8Array,
): BackendRenderResult {
    return result instanceof Uint8Array
        ? { pdf: result, pageCount: 0, warnings: [], diagnostics: [] }
        : result
}

/** Runtime errors and the stack overflow names used by browsers. */
function isWasmTrap(error: unknown): error is Error {
    return (
        error instanceof Error &&
        (error.name === 'RuntimeError' ||
            error.name === 'RangeError' ||
            error.name === 'InternalError')
    )
}

/** A render's progress, throttled like the native addon's. */
function throttled(progress: BackendProgress | undefined) {
    return progress && throttleProgress(progress)
}

function stoppedError(trap: Error): Error {
    return engineError(
        'INTERNAL',
        `the WebAssembly engine stopped: ${trap.message}`,
        undefined,
        { cause: trap },
    )
}

function checkSize(bytes: number, limit: number, subject: string): void {
    if (bytes > limit) {
        throw engineError(
            'LIMIT_EXCEEDED',
            `${subject} ${bytes} bytes, the limit is ${limit}`,
        )
    }
}

/** Creates an engine with its options and registers `fonts` in order. */
function createInstance(
    binding: WasmBinding,
    {
        strict,
        imageCacheBytes,
        shapedRunsMax,
        limits,
        theme,
        fontFallback,
    }: BackendOptions,
    fonts: readonly RegisteredFont[],
    values: WasmValues | undefined,
): WasmEngine {
    const options = new binding.EngineOptions()
    options.strict = strict
    options.imageCacheBytes = imageCacheBytes
    options.shapedRunsMax = shapedRunsMax
    for (const [name, value] of Object.entries(limits ?? {})) {
        if (value !== undefined) options.setLimit(name, value)
    }
    if (theme !== undefined) {
        for (const { css, scopes, source } of theme.stylesheets) {
            options.addThemeStylesheet(css, [...scopes], source)
        }
        for (const [name, value] of theme.variables) {
            options.addThemeVariable(name, value)
        }
        options.rootFontSize = theme.rootFontSize
    }
    for (const { script, language, families } of fontFallback ?? []) {
        options.addFontFallback(script, families, language)
    }
    if (values !== undefined) return values.instantiateEngine(options, fonts)

    const { Engine } = binding as unknown as LegacyBinding
    if (typeof Engine.withFonts === 'function') {
        return Engine.withFonts(options, fonts)
    }
    const engine = new Engine(options)
    try {
        for (const [font, isDefault] of fonts) {
            checkSize(font.byteLength, engine.maxFontBytes, 'font has')
            if (isDefault) engine.registerDefaultFont(font)
            else engine.registerFont(font)
        }
    } catch (error) {
        if (!isWasmTrap(error)) {
            try {
                engine.free()
            } catch {
                // Preserve the registration error.
            }
        }
        throw error
    }
    return engine
}

/**
 * The WebAssembly engine. It renders on the calling thread: `render` and
 * `renderDetailed` return promises for API parity, but block the thread
 * while the engine works, so a signal cannot stop a running render (the
 * engine layer checks it before each render). It has no threads.
 *
 * Progress arrives synchronously while the engine works, throttled like
 * the native addon's.
 *
 * Documents are checked against `maxInputBytes` and `maxAssetBytes` before
 * they are copied into WebAssembly memory, which never shrinks. A trap (a
 * Rust panic aborts the module) fails its call with `INTERNAL` and
 * instantiates the module again; the next call creates the engine anew
 * with the same options and every font registered so far.
 */
export function createWasmBackend(
    binding: WasmBinding,
    options: BackendOptions,
): Backend {
    assertIrVersion('WebAssembly', binding.irVersion())
    const values = binding.createWasmValues?.(binding, {
        engineError,
        withEngineErrorData,
    })
    // Every font in registration order, registered again after a reset.
    const fonts: RegisteredFont[] = [
        ...options.fonts.map((font) => [font, false] as const),
        ...options.defaultFonts.map((font) => [font, true] as const),
    ]
    function newEngine() {
        try {
            return createInstance(binding, options, fonts, values)
        } catch (error) {
            throw values?.decodeWasmError(error) ?? error
        }
    }
    let engine: WasmEngine
    try {
        engine = newEngine()
    } catch (error) {
        if (!isWasmTrap(error)) throw error
        resetModule(binding, error)
        throw stoppedError(error)
    }
    // A reset registers copies of the caller's fonts as the engine read
    // them: the caller may change or transfer its buffers later. The
    // default fonts belong to the package.
    for (const [index, font] of options.fonts.entries()) {
        fonts[index] = [new Uint8Array(font), false]
    }
    let generation = restartsOf(binding)
    // Engines created again get the same options, so the same limits.
    const { maxInputBytes, maxAssetBytes, maxFontBytes } = engine
    // Why the module could not be instantiated again; the engine refuses
    // every further call then.
    let stopped: unknown

    /** This engine on the current instance, created again after a reset. */
    function current(): WasmEngine {
        if (stopped !== undefined) {
            throw engineError(
                'INTERNAL',
                'this WebAssembly engine stopped after an internal error, and its module could not be instantiated again',
                undefined,
                { cause: stopped },
            )
        }
        const latest = restartsOf(binding)
        if (generation !== latest) {
            try {
                engine = newEngine()
            } catch (error) {
                stopped = error
                if (isWasmTrap(error)) resetModule(binding, error)
                throw engineError(
                    'INTERNAL',
                    `the WebAssembly engine could not be created again: ${errorMessage(error)}`,
                    undefined,
                    { cause: error },
                )
            }
            generation = latest
        }
        return engine
    }

    function guard<T>(run: (engine: WasmEngine) => T): T {
        const target = current()
        try {
            return run(target)
        } catch (error) {
            if (!isWasmTrap(error)) throw error
            stopped = resetModule(binding, error)
            throw stoppedError(error)
        }
    }

    function checkSizes(input: Uint8Array, assets: Uint8Array[]) {
        if (values !== undefined) return
        const assetBytes = assets.reduce(
            (total, asset) => total + asset.byteLength,
            0,
        )
        checkSize(assetBytes, maxAssetBytes, 'assets have')
        checkSize(input.byteLength, maxInputBytes, 'input has')
    }
    function renderSync({ ir, assets }: EncodedDocument): Uint8Array {
        checkSizes(ir, assets)
        return guard((target) => target.render(ir, assets))
    }

    return {
        name: 'wasm',
        version: binding.engineVersion(),
        themeWarnings: guard((target) => target.themeWarnings()),
        threads: 1,
        render: async ({ ir, assets }, _signal, progress) => {
            checkSizes(ir, assets)
            return guard((target) =>
                target.render(ir, assets, throttled(progress)),
            )
        },
        renderDetailed: async ({ ir, assets }, _signal, progress) => {
            checkSizes(ir, assets)
            return guard((target) =>
                target.renderDetailed(ir, assets, throttled(progress)),
            )
        },
        renderSync,
        renderDetailedSync: ({ ir, assets }) => {
            checkSizes(ir, assets)
            return guard((target) => target.renderDetailed(ir, assets))
        },
        renderMarkup: async (
            { markup, assets, channel },
            _signal,
            progress,
        ) => {
            checkSizes(markup, assets)
            return guard((target) =>
                target.renderMarkup(
                    markup,
                    assets,
                    channel,
                    throttled(progress),
                ),
            )
        },
        renderMarkupDetailed: async (
            { markup, assets, channel },
            _signal,
            progress,
        ) => {
            checkSizes(markup, assets)
            return guard((target) =>
                target.renderMarkupDetailed(
                    markup,
                    assets,
                    channel,
                    throttled(progress),
                ),
            )
        },
        renderPreview: async ({ ir, assets }, request, _signal, progress) => {
            checkSizes(ir, assets)
            const report = throttled(progress)
            return guard((target) =>
                previewResult(
                    target.renderPreview?.(ir, assets, request, report) ??
                        target.renderDetailed(ir, assets, report),
                ),
            )
        },
        renderMarkupPreview: async (
            { markup, assets, channel },
            request,
            _signal,
            progress,
        ) => {
            checkSizes(markup, assets)
            const report = throttled(progress)
            return guard((target) =>
                previewResult(
                    target.renderMarkupPreview?.(
                        markup,
                        assets,
                        channel,
                        request,
                        report,
                    ) ??
                        target.renderMarkupDetailed(
                            markup,
                            assets,
                            channel,
                            report,
                        ),
                ),
            )
        },
        exportPages: async (source, pages) =>
            guard((target) => target.exportPages(source, pages)),
        mergePdfs: async (sources, parts) =>
            guard((target) => target.mergePdfs(sources, parts)),
        getInvoiceFile: async (source) =>
            guard((target) => target.getInvoiceFile(source)),
        markupDebugPaths: (markup) => {
            const view =
                values === undefined
                    ? markup.byteLength <= maxInputBytes
                        ? markup
                        : undefined
                    : values.prepareDebugMarkup(markup, maxInputBytes)
            if (view === undefined) return []
            const debug = values ?? (binding as unknown as LegacyBinding)
            return guard(() => debug.markupDebugPaths(view))
        },
        stats: () => guard((target) => target.stats()),
        registerFont: (font) => {
            if (values === undefined)
                checkSize(font.byteLength, maxFontBytes, 'font has')
            guard((target) => target.registerFont(font))
            fonts.push([new Uint8Array(font), false])
        },
        close: () => {
            // An engine of an earlier or trapped instance is left to the
            // collector: freeing it could free memory of the current one.
            if (stopped !== undefined || generation !== restartsOf(binding)) {
                return
            }
            try {
                engine.free()
            } catch {
                // Nothing refers to the engine any more either way.
            }
        },
    }
}
