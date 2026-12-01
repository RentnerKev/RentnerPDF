import { assertIrVersion } from '../../ir/version.ts'
import type { WasmBinding } from '../../wasm/loader.ts'
import type { Backend, BackendOptions } from '../Types/backend.ts'

/**
 * The WebAssembly engine. It renders on the calling thread: `render` and
 * `renderDetailed` return promises for API parity, but block the thread
 * while the engine works, so a signal cannot stop a running render (the
 * engine layer checks it before each render). It has no threads.
 */
export function createWasmBackend(
    binding: WasmBinding,
    {
        fonts,
        defaultFonts,
        strict,
        imageCacheBytes,
        shapedRunsMax,
        limits,
        theme,
    }: BackendOptions,
): Backend {
    assertIrVersion('WebAssembly', binding.irVersion())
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
    const engine = new binding.Engine(options)
    try {
        for (const font of fonts) engine.registerFont(font)
        for (const font of defaultFonts) engine.registerDefaultFont(font)
    } catch (error) {
        engine.free()
        throw error
    }
    // A Rust panic traps the module (`panic = abort`); this engine's state
    // may be inconsistent afterwards, so it refuses further renders.
    let trap: unknown
    const guard = <T>(run: () => T): T => {
        if (trap !== undefined) {
            throw new Error(
                'INTERNAL: this WebAssembly engine stopped after an internal error; create a new engine',
                { cause: trap },
            )
        }
        try {
            return run()
        } catch (error) {
            // `WebAssembly.RuntimeError`, by name: no DOM types needed.
            if (!(error instanceof Error) || error.name !== 'RuntimeError') {
                throw error
            }
            trap = error
            throw new Error(
                `INTERNAL: the WebAssembly engine stopped: ${error.message}`,
                { cause: error },
            )
        }
    }
    return {
        name: 'wasm',
        themeWarnings: engine.themeWarnings(),
        threads: 1,
        render: async ({ ir, assets }) =>
            guard(() => engine.render(ir, assets)),
        renderDetailed: async ({ ir, assets }) =>
            guard(() => engine.renderDetailed(ir, assets)),
        renderSync: ({ ir, assets }) => guard(() => engine.render(ir, assets)),
        renderMarkup: async ({ markup, assets, channel }) =>
            guard(() => engine.renderMarkup(markup, assets, channel)),
        renderMarkupDetailed: async ({ markup, assets, channel }) =>
            guard(() => engine.renderMarkupDetailed(markup, assets, channel)),
        markupDebugPaths: (markup) =>
            guard(() => binding.markupDebugPaths(markup)),
        stats: () => guard(() => engine.stats()),
        registerFont: (font) => guard(() => engine.registerFont(font)),
        close: () => {
            try {
                engine.free()
            } catch {
                // A trapped module may fail to free; the instance is
                // unusable either way and nothing refers to it any more.
            }
        },
    }
}
