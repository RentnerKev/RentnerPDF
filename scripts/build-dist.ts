import { spawnSync } from 'node:child_process'
import {
    copyFileSync,
    cpSync,
    existsSync,
    mkdirSync,
    readdirSync,
    rmSync,
} from 'node:fs'
import { dirname, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import typescript from 'typescript/package.json' with { type: 'json' }

import { engineInputsSuffix } from './engine-inputs.ts'
import { rewriteDeclarations } from './rewrite-declarations.ts'

const root = fileURLToPath(new URL('../', import.meta.url))
const output = resolve(root, 'dist')
if (dirname(output) !== resolve(root)) {
    throw new Error('Build output must be the package-local dist directory')
}
rmSync(output, { recursive: true, force: true })

// Run tsc's entry point directly with Bun so the build needs no shell shim
// or separate Node.js installation.
const compiler = fileURLToPath(
    new URL(typescript.bin.tsc, import.meta.resolve('typescript/package.json')),
)
const { error, status } = spawnSync(process.execPath, [compiler], {
    cwd: root,
    stdio: 'inherit',
})
if (error !== undefined) throw error
if (status !== 0) process.exit(status ?? 1)

await rewriteDeclarations(output)

// Copy locally built bindings and declarations next to the compiled loaders.
// The release assembler supplies the full engine matrix.
const source = resolve(root, 'web/src')
for (const binding of ['native', 'wasm']) {
    const target = resolve(output, binding)
    mkdirSync(target, { recursive: true })
    copyFileSync(
        resolve(source, binding, 'binding.generated.d.ts'),
        resolve(target, 'binding.generated.d.ts'),
    )
}

for (const file of readdirSync(resolve(source, 'native'))) {
    if (/^rentnerpdf\.[\w-]+\.node$/.test(file))
        copyFileSync(
            resolve(source, 'native', file),
            resolve(output, 'native', file),
        )
}
const wasm = resolve(source, 'wasm/pkg')
if (existsSync(wasm))
    cpSync(wasm, resolve(output, 'wasm/pkg'), {
        recursive: true,
        filter: (file) => !file.endsWith(engineInputsSuffix),
    })

// Ship the default fonts, their license and their sources next to the loader.
cpSync(resolve(source, 'fonts'), resolve(output, 'fonts'), { recursive: true })

// Ship exactly the stylesheet embedded in the engine for Tailwind and editors.
copyFileSync(
    resolve(root, 'core/crates/rentnerpdf/assets/theme/tailwind.css'),
    resolve(output, 'tailwind.css'),
)
