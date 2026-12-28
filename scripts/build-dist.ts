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

import { nativeBindingFile, wasmFiles } from './package-targets.ts'
import manifest from '../package.json' with { type: 'json' }
import { privateModules } from './lib/private-modules.ts'
import { rewriteDeclarations } from './rewrite-declarations.ts'

const root = fileURLToPath(new URL('../', import.meta.url))
const output = resolve(root, 'dist')
if (dirname(output) !== resolve(root)) {
    throw new Error('Build output must be the package-local dist directory')
}

// Inline the modules that only the package root loads, so that importing the
// root reads fewer files. Keeping other modules external preserves their
// identities and asset URLs.
async function bundleRoot(): Promise<void> {
    const entry = resolve(output, 'index.js')
    const publicPaths = Object.values(manifest.exports).flatMap((value) =>
        typeof value === 'string' ? [value] : Object.values(value),
    )
    const code = new Map(
        readdirSync(output, { recursive: true, encoding: 'utf8' })
            .filter((file) => file.endsWith('.js'))
            .map((file) => resolve(output, file))
            .map((path) => [path, readFileSync(path, 'utf8')] as const),
    )
    const modules = privateModules(
        entry,
        code,
        publicPaths.map((path) => resolve(root, path)),
    )
    if (modules.size === 0)
        throw new Error('No module belongs to the package root alone')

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
 * Modules whose computed imports only load absolute URLs: the engine's loader
 * and the invoice reader's native addon.
 */
const absoluteImporters = ['wasm/loader.js', 'invoice/xml-invoice-reader.js']

/** `import(helper(argument))` as `import(argument)`, for every call. */
function withoutImportHelper(code: string): string {
    const call = `import(${importHelper}(`
    let rest = code
    let result = ''
    for (let start = rest.indexOf(call); start !== -1;) {
        let depth = 1
        let end = start + call.length
        for (; end < rest.length && depth > 0; end++) {
            if (rest[end] === '(') depth++
            else if (rest[end] === ')') depth--
        }
        // `end` is one past the helper's closing parenthesis; the import's
        // own must follow it.
        if (depth > 0 || rest[end] !== ')') return code
        result += `${rest.slice(0, start)}import(${rest.slice(start + call.length, end - 1)})`
        rest = rest.slice(end + 1)
        start = rest.indexOf(call)
    }
    return result + rest
}

/**
 * tsc passes the argument of a computed import through a helper for relative
 * paths. The comment that tells Turbopack to keep the import then sits inside
 * the helper's call, where Turbopack does not look, and browser bundles carry
 * the helper. These modules only import absolute URLs, so their imports go
 * without it.
 */
function unwrapAbsoluteImports(): void {
    for (const file of absoluteImporters) {
        const path = resolve(output, file)
        const code = withoutImportHelper(
            readFileSync(path, 'utf8').replace(
                new RegExp(`^var ${importHelper} = [^]*?\\n};\\n`),
                '',
            ),
        )
        if (code.includes(importHelper))
            throw new Error(`Cannot remove ${importHelper} from ${file}`)
        writeFileSync(path, code)
    }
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
unwrapAbsoluteImports()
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
