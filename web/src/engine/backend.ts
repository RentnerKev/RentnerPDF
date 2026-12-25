import { nativeBinding } from '../native/loader.ts'
import type { NativeBinding } from '../native/Types/loader.types.ts'
import { loadWasmBinding } from '../wasm/loader.ts'
import type {
    WasmBinding,
    WasmModuleSource,
} from '../wasm/Types/binding.types.ts'
import { createNativeBackend } from './backends/native.ts'
import { createWasmBackend } from './backends/wasm.ts'
import { errorMessage } from './errors.ts'
import type {
    Backend,
    BackendChoice,
    BackendOptions,
} from './Types/backend.types.ts'

/** How the bindings are loaded; tests replace them. */
export interface BackendLoaders {
    readonly native: () => NativeBinding
    readonly wasm: (
        module?: WasmModuleSource,
        assetBaseUrl?: string,
    ) => Promise<WasmBinding>
}

/** Where the WebAssembly backend loads from (`EngineOptions`, resolved). */
export interface WasmSource {
    readonly module?: WasmModuleSource | undefined
    readonly assetBaseUrl?: string | undefined
}

const defaultLoaders: BackendLoaders = {
    native: nativeBinding,
    wasm: loadWasmBinding,
}

let fallbackReported = false

/**
 * Loads the chosen backend before constructing its engine. `auto` uses the native addon
 * when it loads and otherwise falls back to WebAssembly, with a one-time
 * console hint. Errors of the engine itself (such as an unsupported font)
 * never cause a fallback.
 */
export async function loadBackend(
    choice: BackendChoice,
    { module, assetBaseUrl }: WasmSource = {},
    loaders: BackendLoaders = defaultLoaders,
): Promise<(options: BackendOptions, closeSignal?: AbortSignal) => Backend> {
    if (choice === 'wasm') {
        const wasm = await loaders.wasm(module, assetBaseUrl)
        return (options) => createWasmBackend(wasm, options)
    }
    let native: NativeBinding
    try {
        native = loaders.native()
    } catch (nativeError) {
        if (choice === 'native') throw nativeError
        let wasm: WasmBinding
        try {
            wasm = await loaders.wasm(module, assetBaseUrl)
        } catch (wasmError) {
            throw new AggregateError(
                [nativeError, wasmError],
                'RentnerPDF could not load its native or WebAssembly engine.',
                { cause: wasmError },
            )
        }
        return (options) => {
            if (!fallbackReported) {
                fallbackReported = true
                console.warn(
                    `RentnerPDF falls back to its WebAssembly engine, which renders on the calling thread: ${errorMessage(nativeError)}`,
                )
            }
            return createWasmBackend(wasm, options)
        }
    }
    return (options, closeSignal) =>
        createNativeBackend(native, options, closeSignal)
}
