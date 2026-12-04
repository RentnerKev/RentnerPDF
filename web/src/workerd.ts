// The entry Cloudflare Workers bundlers resolve through the `workerd`
// export condition: the root API, with createEngine() on the WebAssembly
// engine. The glue and its module are imported statically, so Wrangler
// bundles them into the Worker; the root entry loads them at runtime from
// files or URLs, which a Worker does not have.
import { createEngine as createHostEngine } from './engine/create-engine.ts'
import type { Engine, EngineOptions } from './engine/Types/engine.ts'
import * as glue from './wasm/pkg/rentnerpdf_wasm.js'
import wasmModule from './wasm/pkg/rentnerpdf_wasm_bg.wasm?module'
import { useBundledWasm, type WasmBinding } from './wasm/loader.ts'

export * from './index.ts'

let instantiated: Promise<WasmBinding> | undefined

/**
 * Creates an engine in Cloudflare Workers, on the WebAssembly engine the
 * Worker bundles (`wasmModule` does not apply). A Worker cannot read the
 * bundled Noto Sans files: pass `fonts` (TrueType or OpenType files
 * imported as `Data` modules) and `defaultFont: false`, or an
 * `assetBaseUrl` that serves `fonts/`.
 */
export async function createEngine(
    options: EngineOptions = {},
): Promise<Engine> {
    if (options.defaultFont !== false && options.assetBaseUrl === undefined)
        throw new TypeError(
            'In Cloudflare Workers, pass fonts and defaultFont: false (or an assetBaseUrl that serves fonts/): a Worker cannot read the bundled fonts',
        )
    instantiated ??= glue
        .default({ module_or_path: wasmModule })
        .then(() => glue)
    useBundledWasm(instantiated)
    return createHostEngine({
        ...options,
        backend: options.backend === 'native' ? 'native' : 'wasm',
    })
}
