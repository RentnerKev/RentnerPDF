import {
    copyFileSync,
    cpSync,
    existsSync,
    mkdirSync,
    readdirSync,
} from 'node:fs'
import { fileURLToPath } from 'node:url'
import { resolve } from 'node:path'

// Copy locally built bindings and their generated declarations next to the
// compiled loaders. The release assembler supplies the full engine matrix.
const root = fileURLToPath(new URL('../', import.meta.url))
for (const binding of ['native', 'wasm']) {
    const target = resolve(root, 'dist', binding)
    mkdirSync(target, { recursive: true })
    copyFileSync(
        resolve(root, 'web/src', binding, 'binding.generated.d.ts'),
        resolve(target, 'binding.generated.d.ts'),
    )
}

const native = resolve(root, 'web/src/native')
const wasm = resolve(root, 'web/src/wasm/pkg')
for (const file of readdirSync(native)) {
    if (/^rentnerpdf\.[\w-]+\.node$/.test(file))
        copyFileSync(resolve(native, file), resolve(root, 'dist/native', file))
}
if (existsSync(wasm))
    cpSync(wasm, resolve(root, 'dist/wasm/pkg'), { recursive: true })
