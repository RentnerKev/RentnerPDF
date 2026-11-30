import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { join } from 'node:path'
import { pathToFileURL } from 'node:url'

import { nativeAddon, wasmBindgenDir } from '../paths.ts'
import type {
    Backend,
    BackendId,
    TransferBinding,
} from './Types/binding.types.ts'

/** wasm-bindgen `--target web` glue, reduced to what the harness uses. */
interface WasmGlue extends TransferBinding {
    initSync(options: { module: Uint8Array }): {
        memory: { buffer: ArrayBufferLike }
    }
}

const require = createRequire(import.meta.url)

/** Loads the napi-rs addon built by `bun run build`. */
export function loadNative(): Backend {
    const binding = require(nativeAddon) as TransferBinding
    return { id: 'native', binding, memoryBytes: () => undefined }
}

/** Loads and instantiates the wasm-bindgen module built by `bun run build`. */
export async function loadWasm(): Promise<Backend> {
    const glue = (await import(
        pathToFileURL(join(wasmBindgenDir, 'transfer_wasm.js')).href
    )) as WasmGlue
    const exports = glue.initSync({
        module: readFileSync(join(wasmBindgenDir, 'transfer_wasm_bg.wasm')),
    })
    return {
        id: 'wasm',
        binding: glue,
        memoryBytes: () => exports.memory.buffer.byteLength,
    }
}

export async function loadBackend(id: BackendId): Promise<Backend> {
    return id === 'native' ? loadNative() : loadWasm()
}
