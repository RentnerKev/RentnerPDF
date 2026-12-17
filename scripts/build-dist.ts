import { spawnSync } from 'node:child_process'
import {
    copyFileSync,
    cpSync,
    existsSync,
    mkdirSync,
    readFileSync,
    readdirSync,
    rmSync,
    writeFileSync,
} from 'node:fs'
import { dirname, relative, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import typescript from 'typescript/package.json' with { type: 'json' }

import {
    nativeBindingFile,
    wasmFiles,
} from '../.github/scripts/release/packages.ts'
import manifest from '../package.json' with { type: 'json' }
import { rewriteDeclarations } from './rewrite-declarations.ts'

const root = fileURLToPath(new URL('../', import.meta.url))
const output = resolve(root, 'dist')
if (dirname(output) !== resolve(root)) {
    throw new Error('Build output must be the package-local dist directory')
}

// Inline the root's component and invoice modules. Keeping other modules
// external preserves their identities, asset URLs and Vite's engine guard.
async function bundleRoot(): Promise<void> {
    const entry = resolve(output, 'index.js')
    const modules = new Set(
        [
            'components/components.js',
            'components/invoice-components.js',
            'invoice/cii.js',
            'invoice/create-invoice.js',
            'invoice/decimal.js',
            'invoice/document-attributes.js',
            'invoice/input.js',
            'invoice/invoice-to-xml.js',
            'invoice/ubl.js',
            'invoice/xml.js',
        ].map((file) => resolve(output, file)),
    )
    const publicPaths = Object.values(manifest.exports).flatMap((value) =>
        typeof value === 'string' ? [value] : Object.values(value),
    )
    if (
        [...modules].some((path) => !existsSync(path)) ||
        publicPaths.some((path) => modules.has(resolve(root, path)))
    ) {
        return
    }

    // Keep tsc's output if either an asset URL or another entry starts
    // relying on one of these files as a separate module.
    const parser = new Bun.Transpiler({ loader: 'js' })
    for (const file of readdirSync(output, {
        recursive: true,
        encoding: 'utf8',
    })) {
        if (!file.endsWith('.js')) continue
        const path = resolve(output, file)
        const code = readFileSync(path, 'utf8')
        if (modules.has(path)) {
            if (code.includes('import.meta')) return
        } else if (path !== entry) {
            const shared = parser
                .scanImports(code)
                .some(
                    ({ path: specifier }) =>
                        specifier.startsWith('.') &&
                        modules.has(resolve(dirname(path), specifier)),
                )
            if (shared) return
        }
    }

    const result = await Bun.build({
        entrypoints: [entry],
        target: 'browser',
        format: 'esm',
        packages: 'external',
        plugins: [
            {
                name: 'retain dist module paths',
                setup(build) {
                    build.onResolve(
                        { filter: /^\.{1,2}\// },
                        ({ path, importer }) => {
                            const target = resolve(dirname(importer), path)
                            if (modules.has(target)) return
                            const specifier = relative(
                                output,
                                target,
                            ).replaceAll('\\', '/')
                            return { path: `./${specifier}`, external: true }
                        },
                    )
                },
            },
        ],
    })
    const bundle = result.outputs.find(({ kind }) => kind === 'entry-point')
    if (!result.success || bundle === undefined)
        throw new Error('Cannot bundle the package root', {
            cause: result.logs,
        })
    writeFileSync(entry, await bundle.text())
    for (const path of modules) rmSync(path)
}

const importHelper = '__rewriteRelativeImportExtension'

/**
 * tsc passes the argument of a computed import through a helper for relative
 * paths. The comment that tells Turbopack to keep the import then sits inside
 * the helper's call, where Turbopack does not look. The engine's loader only
 * imports absolute URLs, so its imports go without the helper.
 */
function unwrapEngineImports(): void {
    const path = resolve(output, 'wasm/loader.js')
    const code = readFileSync(path, 'utf8')
        .replace(new RegExp(`^var ${importHelper} = [^]*?\\n};\\n`), '')
        .replaceAll(
            new RegExp(`import\\(${importHelper}\\(([^()]*)\\)\\)`, 'g'),
            'import($1)',
        )
    if (code.includes(importHelper))
        throw new Error(`Cannot remove ${importHelper} from wasm/loader.js`)
    writeFileSync(path, code)
}

rmSync(output, { recursive: true, force: true })

// Run tsc's entry point directly with Bun so the build needs no shell shim
// or separate Node.js installation.
const compiler = fileURLToPath(
    new URL(typescript.bin.tsc, import.meta.resolve('typescript/package.json')),
)
const { error, status } = spawnSync(
    process.execPath,
    [
        compiler,
        '--sourceMap',
        'false',
        '--inlineSources',
        'false',
        '--declarationMap',
        'false',
    ],
    { cwd: root, stdio: 'inherit' },
)
if (error !== undefined) throw error
if (status !== 0) process.exit(status ?? 1)

await rewriteDeclarations(output)
unwrapEngineImports()
await bundleRoot()

// Copy locally built engines and native declarations next to the loaders.
// The release assembler supplies the full engine matrix.
const source = resolve(root, 'web/src')
for (const file of [
    'binding.generated.d.ts',
    'package.json',
    'host.cjs',
    'host.d.cts',
    'unavailable.mjs',
]) {
    copyFileSync(
        resolve(source, 'native', file),
        resolve(output, 'native', file),
    )
}
for (const file of readdirSync(resolve(source, 'native'))) {
    if (nativeBindingFile.test(file))
        copyFileSync(
            resolve(source, 'native', file),
            resolve(output, 'native', file),
        )
}
const wasm = resolve(source, 'wasm/pkg')
if (existsSync(wasm)) {
    const target = resolve(output, 'wasm/pkg')
    mkdirSync(target, { recursive: true })
    for (const file of wasmFiles)
        copyFileSync(resolve(wasm, file), resolve(target, file))
}

// Ship the default fonts, their license and their sources next to the loader.
cpSync(resolve(source, 'fonts'), resolve(output, 'fonts'), { recursive: true })

// Ship exactly the stylesheet embedded in the engine for Tailwind and editors.
copyFileSync(
    resolve(root, 'core/assets/theme/tailwind.css'),
    resolve(output, 'tailwind.css'),
)
