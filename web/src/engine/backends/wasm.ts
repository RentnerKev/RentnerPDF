import { assertIrVersion } from '../../ir/version.ts'
import { withDictionaries } from '../../wasm/dictionaries.ts'
import type {
    RegisteredFont,
    WasmBinding,
    WasmEngine,
    WasmValues,
} from '../../wasm/Types/binding.types.ts'
import type { DictionaryHost } from '../../wasm/Types/dictionary-host.types.ts'
import { encryptionSeed } from '../encryption.ts'
import { engineError, errorMessage, withEngineErrorData } from '../errors.ts'
import { throttleProgress } from '../progress.ts'
import type {
    Backend,
    BackendEncryption,
    BackendOptions,
    BackendProgress,
    BackendRenderResult,
} from '../Types/backend.types.ts'

/**
 * How often each loaded module was instantiated again, keyed by its
 * reset function. The engines of a realm share one instance, so a
 * reset after a trap in one engine retires the engines of all of them.
 */
const restarts = new WeakMap<() => void, number>()

function restartsOf(binding: WasmBinding): number {
    return restarts.get(binding.resetWasm) ?? 0
}

/**
 * Instantiates the module again after a trap and returns why that failed,
 * or `undefined`. Engines of the old instance must never be called or
 * freed afterwards: their pointers refer to its memory.
 */
function resetModule(binding: WasmBinding): unknown {
    try {
        binding.resetWasm()
    } catch (error) {
        return error
    }
    restarts.set(binding.resetWasm, restartsOf(binding) + 1)
    return undefined
}

function outdated(binding: WasmBinding): Error {
    return new Error(
        `the WebAssembly files are from version ${binding.engineVersion()} of @rentnerkev/pdf, which is too old for the installed version; copy dist/wasm/pkg of the installed package again to where assetBaseUrl or RENTNERPDF_WASM_PATH points`,
    )
}

/**
 * The value conversions of the glue. Files copied from a version before
 * 1.2.0 have none, although they read the same IR version.
 */
function valuesOf(binding: WasmBinding): WasmValues {
    if (binding.createWasmValues === undefined) throw outdated(binding)
    return binding.createWasmValues(binding, {
        engineError,
        withEngineErrorData,
    })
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
    values: WasmValues,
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
    return values.instantiateEngine(options, fonts)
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
 *
 * `dictionaries` supplies an engine for browsers, which has none of its own:
 * a render that misses one starts again once it is loaded.
 */
export function createWasmBackend(
    binding: WasmBinding,
    options: BackendOptions,
    dictionaries?: DictionaryHost,
): Backend {
    assertIrVersion('WebAssembly', binding.irVersion())
    const values = valuesOf(binding)
    // Every font in registration order, registered again after a reset.
    const fonts: RegisteredFont[] = [
        ...options.fonts.map((font) => [font, false] as const),
        ...options.defaultFonts.map((font) => [font, true] as const),
    ]
    function newEngine() {
        try {
            return createInstance(binding, options, fonts, values)
        } catch (error) {
            throw values.decodeWasmError(error)
        }
    }
    let engine: WasmEngine
    try {
        engine = newEngine()
    } catch (error) {
        if (!isWasmTrap(error)) throw error
        resetModule(binding)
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
    const { maxInputBytes } = engine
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
                if (isWasmTrap(error)) resetModule(binding)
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
            stopped = resetModule(binding)
            throw stoppedError(error)
        }
    }

    async function render<T>(run: (engine: WasmEngine) => T): Promise<T> {
        return dictionaries === undefined
            ? guard(run)
            : withDictionaries(() => guard(run), dictionaries)
    }

    function encryptPdf(
        source: Uint8Array,
        encryption: BackendEncryption,
    ): Uint8Array {
        return guard((target) => {
            if (target.encryptPdf === undefined) throw outdated(binding)
            return target.encryptPdf(source, encryption, encryptionSeed())
        })
    }

    return {
        name: 'wasm',
        version: binding.engineVersion(),
        themeWarnings: guard((target) => target.themeWarnings()),
        threads: 1,
        render: ({ ir, assets }, _signal, progress) => {
            const report = throttled(progress)
            return render((target) => target.render(ir, assets, report))
        },
        renderDetailed: ({ ir, assets }, _signal, progress) => {
            const report = throttled(progress)
            return render((target) => target.renderDetailed(ir, assets, report))
        },
        renderSync: ({ ir, assets }) =>
            guard((target) => target.render(ir, assets)),
        renderDetailedSync: ({ ir, assets }) =>
            guard((target) => target.renderDetailed(ir, assets)),
        renderMarkup: ({ markup, assets, channel }, _signal, progress) => {
            const report = throttled(progress)
            return render((target) =>
                target.renderMarkup(markup, assets, channel, report),
            )
        },
        renderMarkupDetailed: (
            { markup, assets, channel },
            _signal,
            progress,
        ) => {
            const report = throttled(progress)
            return render((target) =>
                target.renderMarkupDetailed(markup, assets, channel, report),
            )
        },
        renderPreview: ({ ir, assets }, request, _signal, progress) => {
            const report = throttled(progress)
            return render((target) =>
                previewResult(
                    target.renderPreview?.(ir, assets, request, report) ??
                        target.renderDetailed(ir, assets, report),
                ),
            )
        },
        renderMarkupPreview: (
            { markup, assets, channel },
            request,
            _signal,
            progress,
        ) => {
            const report = throttled(progress)
            return render((target) =>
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
        encryptPdf: async (source, encryption) =>
            encryptPdf(source, encryption),
        encryptPdfSync: encryptPdf,
        getInvoiceFile: async (source) =>
            guard((target) => target.getInvoiceFile(source)),
        markupDebugPaths: (markup) => {
            const view = values.prepareDebugMarkup(markup, maxInputBytes)
            return view === undefined
                ? []
                : guard(() => values.markupDebugPaths(view))
        },
        stats: () => guard((target) => target.stats()),
        registerFont: (font) => {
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
