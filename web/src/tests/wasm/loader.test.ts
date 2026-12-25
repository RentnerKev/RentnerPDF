// Where the WebAssembly engine comes from. Each test loads a fresh copy of
// the loader: a loader keeps the first engine it has loaded.
import { afterEach, beforeEach, expect, test } from 'bun:test'
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { pathToFileURL } from 'node:url'
import type { WasmBinding } from '../../wasm/Types/binding.types.ts'

let folder: string
const path = process.env.RENTNERPDF_WASM_PATH
beforeEach(() => {
    folder = mkdtempSync(join(tmpdir(), 'rentnerpdf-loader-'))
})
afterEach(() => {
    rmSync(folder, { recursive: true, force: true })
    if (path === undefined) delete process.env.RENTNERPDF_WASM_PATH
    else process.env.RENTNERPDF_WASM_PATH = path
})

let copies = 0
async function freshLoader() {
    return (await import(
        `../../wasm/loader.ts?copy=${++copies}`
    )) as typeof import('../../wasm/loader.ts')
}

/** Glue that keeps what it was asked to instantiate. */
function writeGlue(name: string): string {
    const file = join(folder, name)
    writeFileSync(
        file,
        'export let source\nexport default async (input) => { source = input?.module_or_path }\n',
    )
    return file
}
function sourceOf(binding: WasmBinding) {
    return (binding as unknown as { readonly source: unknown }).source
}

test('a module given as a file URL is read from disk', async () => {
    process.env.RENTNERPDF_WASM_PATH = writeGlue('glue.mjs')
    const file = join(folder, 'engine.wasm')
    writeFileSync(file, Uint8Array.of(4, 5, 6))
    const url = pathToFileURL(file)
    for (const module of [url, url.href]) {
        // eslint-disable-next-line no-await-in-loop -- The copies share one glue.
        const { loadWasmBinding } = await freshLoader()
        // eslint-disable-next-line no-await-in-loop -- See above.
        const binding = await loadWasmBinding(module)
        expect(new Uint8Array(sourceOf(binding) as Uint8Array)).toEqual(
            Uint8Array.of(4, 5, 6),
        )
    }
})

test('other modules go to the glue as they are', async () => {
    process.env.RENTNERPDF_WASM_PATH = writeGlue('glue.mjs')
    for (const module of [
        Uint8Array.of(1),
        'https://cdn.example.test/engine.wasm',
        new URL('https://cdn.example.test/engine.wasm'),
        new WebAssembly.Module(Uint8Array.of(0, 97, 115, 109, 1, 0, 0, 0)),
    ]) {
        // eslint-disable-next-line no-await-in-loop -- The copies share one glue.
        const { loadWasmBinding } = await freshLoader()
        // eslint-disable-next-line no-await-in-loop -- See above.
        expect(sourceOf(await loadWasmBinding(module))).toBe(module)
    }
})

test('names every place it tried, then tries again', async () => {
    process.env.RENTNERPDF_WASM_PATH = join(folder, 'missing.mjs')
    const base = pathToFileURL(join(folder, 'nowhere/')).href
    const { loadWasmBinding } = await freshLoader()
    const error = (await loadWasmBinding(undefined, base).catch(
        (caught: unknown) => caught,
    )) as Error
    expect(error.message).toStartWith(
        'Cannot load the RentnerPDF WebAssembly engine.',
    )
    expect(error.cause).toHaveLength(2)

    process.env.RENTNERPDF_WASM_PATH = writeGlue('glue.mjs')
    const module = Uint8Array.of(1)
    const binding = loadWasmBinding(module, base)
    expect(loadWasmBinding()).toBe(binding)
    expect(sourceOf(await binding)).toBe(module)
})

test('a bundle hands over the engine it has instantiated', async () => {
    const own = {} as WasmBinding
    const { loadWasmBinding, useBundledWasm } = await freshLoader()
    const failure = new Error('no WebAssembly here')
    useBundledWasm(Promise.reject(failure))
    await expect(loadWasmBinding()).rejects.toThrow(failure)
    // After a failure, the next engine counts. Later ones do not.
    useBundledWasm(Promise.resolve(own))
    useBundledWasm(Promise.resolve({} as WasmBinding))
    expect(await loadWasmBinding()).toBe(own)
})
