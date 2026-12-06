import { assertIrVersion } from '../../ir/version.ts'
import type { WasmBinding } from '../../wasm/loader.ts'
import { engineError } from '../errors.ts'
import type { Backend, BackendOptions } from '../Types/backend.ts'

type WasmEngine = InstanceType<WasmBinding['Engine']>

/** A font as the engine registered it: a user font or a default font. */
type RegisteredFont = readonly [bytes: Uint8Array, isDefault: boolean]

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

/**
 * Whether an error means the module trapped: `WebAssembly.RuntimeError`
 * (a Rust panic, `panic = abort`, or an out-of-bounds access) or a stack
 * overflow (`RangeError` in V8 and JavaScriptCore, `InternalError` in
 * SpiderMonkey). By name: no DOM types needed. The engine's own errors are
 * plain `Error`s with engine error data.
 */
const isTrap = (error: unknown): error is Error =>
    error instanceof Error &&
    (error.name === 'RuntimeError' ||
        error.name === 'RangeError' ||
        error.name === 'InternalError')

const stoppedError = (trap: Error): Error =>
    engineError(
        'INTERNAL',
        `the WebAssembly engine stopped: ${trap.message}`,
        undefined,
        { cause: trap },
    )

/** Rejects an oversized font before passing its bytes through the binding. */
function checkFontSize(font: Uint8Array, limit: number): void {
    if (font.byteLength > limit) {
        throw engineError(
            'LIMIT_EXCEEDED',
            `font has ${font.byteLength} bytes, the limit is ${limit}`,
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
    if (typeof binding.Engine.withFonts === 'function')
        return binding.Engine.withFonts(options, fonts)
    // Older glue from RENTNERPDF_WASM_PATH can still use the same IR.
    const engine = new binding.Engine(options)
    try {
        for (const [bytes, isDefault] of fonts) {
            checkFontSize(bytes, engine.maxFontBytes)
            if (isDefault) engine.registerDefaultFont(bytes)
            else engine.registerFont(bytes)
        }
    } catch (error) {
        try {
            engine.free()
        } catch {
            // A trapped module may fail to free; the error below says why.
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
    let engine: WasmEngine
    try {
        engine = createInstance(binding, options, fonts)
    } catch (error) {
        if (!isTrap(error)) throw error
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
                engine = createInstance(binding, options, fonts)
            } catch (error) {
                stopped = error
                if (isTrap(error)) resetModule(binding, error)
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
            return run(target)
        } catch (error) {
            if (!isTrap(error)) throw error
            stopped = resetModule(binding, error)
            throw stoppedError(error)
        }
    }

    // The engine's own first checks (decode.rs), with its messages.
    const checkSizes = (input: Uint8Array, assets: readonly Uint8Array[]) => {
        const assetBytes = assets.reduce(
            (total, asset) => total + asset.byteLength,
            0,
        )
        if (assetBytes > maxAssetBytes) {
            throw engineError(
                'LIMIT_EXCEEDED',
                `assets have ${assetBytes} bytes, the limit is ${maxAssetBytes}`,
            )
        }
        if (input.byteLength > maxInputBytes) {
            throw engineError(
                'LIMIT_EXCEEDED',
                `input has ${input.byteLength} bytes, the limit is ${maxInputBytes}`,
            )
        }
    }

    return {
        name: 'wasm',
        version: binding.engineVersion(),
        themeWarnings: engine.themeWarnings(),
        threads: 1,
        render: async ({ ir, assets }) => {
            checkSizes(ir, assets)
            return guard((target) => target.render(ir, assets))
        },
        renderDetailed: async ({ ir, assets }) => {
            checkSizes(ir, assets)
            return guard((target) => target.renderDetailed(ir, assets))
        },
        renderSync: ({ ir, assets }) => {
            checkSizes(ir, assets)
            return guard((target) => target.render(ir, assets))
        },
        renderMarkup: async ({ markup, assets, channel }) => {
            checkSizes(markup, assets)
            return guard((target) =>
                target.renderMarkup(markup, assets, channel),
            )
        },
        renderMarkupDetailed: async ({ markup, assets, channel }) => {
            checkSizes(markup, assets)
            return guard((target) =>
                target.renderMarkupDetailed(markup, assets, channel),
            )
        },
        // Larger markup has no paths: the engine refused to render it.
        markupDebugPaths: (markup) =>
            markup.byteLength > maxInputBytes
                ? []
                : guard(() => binding.markupDebugPaths(markup)),
        stats: () => guard((target) => target.stats()),
        registerFont: (font) => {
            checkFontSize(font, maxFontBytes)
            guard((target) => target.registerFont(font))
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
