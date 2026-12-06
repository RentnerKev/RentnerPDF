import { assertIrVersion } from '../../ir/version.ts'
import type { WasmBinding } from '../../wasm/loader.ts'
import {
    decodeWasmError,
    instantiateEngine,
    isWasmTrap,
    markupDebugPaths,
    prepareDebugMarkup,
    prepareFont,
    prepareRenderBuffers,
    type RegisteredFont,
    type WasmEngine,
} from '../../wasm/values.ts'
import { engineError } from '../errors.ts'
import type { Backend, BackendOptions, EncodedDocument } from '../Types/backend.ts'

/**
 * How often each loaded module was instantiated again, keyed by its
 * `__wbg_reset_state`: the engines of a realm share one instance, so a
 * reset after a trap in one engine retires the engines of all of them.
 */
const restarts = new WeakMap<() => void, number>()

/** The reset function of the glue; builds without it cannot recover. */
const resetOf = (binding: WasmBinding): (() => void) | undefined => {
    // oxlint-disable-next-line no-underscore-dangle -- wasm-bindgen's name
    const reset = binding.__wbg_reset_state
    return typeof reset === 'function' ? reset : undefined
}

const restartsOf = (binding: WasmBinding): number => {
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

const stoppedError = (trap: Error): Error =>
    engineError(
        'INTERNAL',
        `the WebAssembly engine stopped: ${trap.message}`,
        undefined,
        { cause: trap },
    )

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
    return instantiateEngine(binding, options, fonts)
}

/**
 * The WebAssembly engine. It renders on the calling thread: `render` and
 * `renderDetailed` return promises for API parity, but block the thread
 * while the engine works, so a signal cannot stop a running render (the
 * engine layer checks it before each render). It has no threads.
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
    // Every font in registration order; the same buffers are registered
    // again after a reset.
    const fonts: RegisteredFont[] = [
        ...options.fonts.map((font) => [font, false] as const),
        ...options.defaultFonts.map((font) => [font, true] as const),
    ]
    const invoke = <T>(run: () => T): T => {
        try {
            return run()
        } catch (error) {
            throw decodeWasmError(binding, error)
        }
    }
    const newEngine = () => invoke(() => createInstance(binding, options, fonts))
    let engine: WasmEngine
    try {
        engine = newEngine()
    } catch (error) {
        if (!isWasmTrap(error)) throw error
        resetModule(binding, error)
        throw stoppedError(error)
    }
    let generation = restartsOf(binding)
    // Engines created again get the same options, so the same limits.
    const { maxInputBytes, maxAssetBytes, maxFontBytes } = engine
    // Why the module could not be instantiated again; the engine refuses
    // every further call then.
    let stopped: unknown

    /** This engine on the current instance, created again after a reset. */
    const current = (): WasmEngine => {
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
                    `the WebAssembly engine could not be created again: ${error instanceof Error ? error.message : String(error)}`,
                    undefined,
                    { cause: error },
                )
            }
            generation = latest
        }
        return engine
    }

    const guard = <T>(run: (engine: WasmEngine) => T): T => {
        const target = current()
        try {
            return invoke(() => run(target))
        } catch (error) {
            if (!isWasmTrap(error)) throw error
            stopped = resetModule(binding, error)
            throw stoppedError(error)
        }
    }

    const prepareBuffers = (input: Uint8Array, assets: Uint8Array[]) =>
        prepareRenderBuffers(input, assets, maxInputBytes, maxAssetBytes)
    const renderSync = ({ ir, assets }: EncodedDocument): Uint8Array => {
        const buffers = prepareBuffers(ir, assets)
        return guard((target) => target.render(...buffers))
    }

    return {
        name: 'wasm',
        version: binding.engineVersion(),
        themeWarnings: guard((target) => target.themeWarnings()),
        threads: 1,
        render: async (document) => renderSync(document),
        renderDetailed: async ({ ir, assets }) => {
            const buffers = prepareBuffers(ir, assets)
            return guard((target) => target.renderDetailed(...buffers))
        },
        renderSync,
        renderMarkup: async ({ markup, assets, channel }) => {
            const buffers = prepareBuffers(markup, assets)
            return guard((target) =>
                target.renderMarkup(...buffers, channel),
            )
        },
        renderMarkupDetailed: async ({ markup, assets, channel }) => {
            const buffers = prepareBuffers(markup, assets)
            return guard((target) =>
                target.renderMarkupDetailed(...buffers, channel),
            )
        },
        markupDebugPaths: (markup) => {
            const view = prepareDebugMarkup(markup, maxInputBytes)
            return view === undefined
                ? []
                : guard(() => markupDebugPaths(binding, view))
        },
        stats: () => guard((target) => target.stats()),
        registerFont: (font) => {
            const bytes = prepareFont(font, maxFontBytes)
            guard((target) => target.registerFont(bytes))
            fonts.push([font, false])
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
