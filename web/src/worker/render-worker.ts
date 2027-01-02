// The render worker of the package, bundled as wasm/pkg/rentnerpdf_worker.js:
// `createWorkerEngine()` starts it when the application passes no worker. It
// holds the TypeScript around the WebAssembly module and loads the module and
// the fonts from the URLs that the page names.
import { createWasmBackend } from '../engine/backends/wasm.ts'
import { readFontFile } from '../engine/default-fonts.ts'
import { engineError, errorMessage } from '../engine/errors.ts'
import type { Backend } from '../engine/Types/backend.types.ts'
import * as binding from '../wasm/abi.ts'
import { dictionaryTimeoutMs, withDictionaries } from '../wasm/dictionaries.ts'
import type { DictionaryHost } from '../wasm/Types/dictionary-host.types.ts'
import { serveWorker } from './serve.ts'
import type { WorkerEngineInit } from './Types/protocol.types.ts'
import type { RenderWorkerPort } from './Types/worker-engine.types.ts'

/** Names the file in the error: a page cannot see the requests of a worker. */
async function loaded<T>(what: string, file: unknown, loading: Promise<T>) {
    try {
        return await loading
    } catch (error) {
        throw engineError(
            'INTERNAL',
            `Cannot load ${what}${typeof file === 'string' ? ` from ${file}` : ''}: ${errorMessage(error)}`,
        )
    }
}

async function openBackend({
    settings,
    defaultFont,
    wasmModule,
    files,
}: WorkerEngineInit): Promise<Backend> {
    if (files === undefined)
        throw new TypeError(
            'this render worker belongs to createWorkerEngine() without worker',
        )
    const module = wasmModule ?? files.module
    const [, defaultFonts] = await Promise.all([
        loaded(
            'the RentnerPDF WebAssembly engine',
            module,
            binding.default({ module_or_path: module }),
        ),
        defaultFont
            ? Promise.all(
                  files.fonts.map((url) =>
                      loaded('a default font', url, readFontFile(new URL(url))),
                  ),
              )
            : [],
    ])
    const dictionaries: DictionaryHost = {
        takeMissing: binding.takeMissingDictionaries,
        supply: (slot) => {
            const url = files.dictionaries[slot]!
            return loaded(
                'a dictionary for line breaks',
                url,
                readFontFile(
                    new URL(url),
                    AbortSignal.timeout(dictionaryTimeoutMs),
                ).then((file) => binding.supplyDictionary(slot, file)),
            )
        },
    }
    return createWasmBackend(binding, { ...settings, defaultFonts }, (run) =>
        withDictionaries(run, dictionaries),
    )
}

serveWorker(globalThis as unknown as RenderWorkerPort, openBackend)
