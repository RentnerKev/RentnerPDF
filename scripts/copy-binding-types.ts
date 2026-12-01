import { copyFileSync, mkdirSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { resolve } from 'node:path'

// tsc does not emit hand-maintained declaration files. The compiled loaders
// reference the generated binding declarations, so ship them next to them.
// Native binaries ship in the platform packages, the WebAssembly engine in
// @rentnerkev/pdf-wasm; both are resolved at runtime.
const root = fileURLToPath(new URL('../', import.meta.url))
for (const binding of ['native', 'wasm']) {
    const target = resolve(root, 'dist', binding)
    mkdirSync(target, { recursive: true })
    copyFileSync(
        resolve(root, 'web/src', binding, 'binding.generated.d.ts'),
        resolve(target, 'binding.generated.d.ts'),
    )
}
