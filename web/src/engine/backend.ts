import { type NativeBinding, nativeBinding } from '../native/loader.ts'
import {
    loadWasmBinding,
    type WasmBinding,
    type WasmModuleSource,
} from '../wasm/loader.ts'
import { createNativeBackend } from './backends/native.ts'
import { createWasmBackend } from './backends/wasm.ts'
import type { Backend, BackendChoice, BackendOptions } from './Types/backend.ts'

/** How the bindings are loaded; tests replace them. */
export interface BackendLoaders {
    readonly native: () => NativeBinding
    readonly wasm: (module?: WasmModuleSource) => Promise<WasmBinding>
}

const defaultLoaders: BackendLoaders = {
    native: nativeBinding,
    wasm: loadWasmBinding,
}

let fallbackReported = false

const reason = (error: unknown): string =>
    error instanceof Error ? error.message : String(error)

/**
 * Creates the engine of the chosen backend. `auto` uses the native addon
 * when it loads and otherwise falls back to WebAssembly, with a one-time
 * console hint. Errors of the engine itself (such as an unsupported font)
 * never cause a fallback.
 */
export async function createBackend(
    choice: BackendChoice,
    options: BackendOptions,
    wasmModule?: WasmModuleSource,
    loaders: BackendLoaders = defaultLoaders,
): Promise<Backend> {
    if (choice === 'wasm') {
        return createWasmBackend(await loaders.wasm(wasmModule), options)
    }
    let native: NativeBinding
    try {
        native = loaders.native()
    } catch (nativeError) {
        if (choice === 'native') throw nativeError
        let wasm: WasmBinding
        try {
            wasm = await loaders.wasm(wasmModule)
        } catch (wasmError) {
            throw new AggregateError(
                [nativeError, wasmError],
                'RentnerPDF has no engine here: the native binding does not load and the WebAssembly engine (@rentnerkev/pdf-wasm) is not available.',
                { cause: wasmError },
            )
        }
        if (!fallbackReported) {
            fallbackReported = true
            console.warn(
                `RentnerPDF falls back to its WebAssembly engine, which renders on the calling thread: ${reason(nativeError)}`,
            )
        }
        return createWasmBackend(wasm, options)
    }
    return createNativeBackend(native, options)
}
