// Run by asset-base.test.ts in a process of its own: creates a WebAssembly
// engine with `assetBaseUrl` (argv[2], a copy of the package's `wasm/pkg/`
// and `fonts/` without a trailing slash) and compares it with the native
// engine.
import { createEngine, type DocumentInput } from '../../index.ts'
import { loadWasmBinding } from '../../wasm/loader.ts'

const hello: DocumentInput = {
    pages: [{ children: [{ t: 'text', text: 'Hello, world!' }] }],
}

const engine = await createEngine({
    backend: 'wasm',
    assetBaseUrl: process.argv[2],
})
// The realm's binding, loaded by the engine above.
const binding: object = await loadWasmBinding()
const native = await createEngine({ backend: 'native' })
const [fromBase, fromPackage] = await Promise.all([
    engine.render(hello),
    native.render(hello),
])
await Promise.all([engine.close(), native.close()])
console.log(
    JSON.stringify({
        backend: engine.backend,
        glue: Reflect.get(binding, 'loadedFrom'),
        sameBytes:
            fromBase.byteLength === fromPackage.byteLength &&
            fromBase.every((byte, index) => byte === fromPackage[index]),
    }),
)
