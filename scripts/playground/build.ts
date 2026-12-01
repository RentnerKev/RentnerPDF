import { existsSync } from 'node:fs'
import {
    copyFile,
    mkdir,
    readdir,
    readFile,
    rm,
    writeFile,
} from 'node:fs/promises'
import { join, relative, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { compileCss } from './tailwind.ts'
import type { PlaygroundBuildOptions } from './Types/playground.ts'

// Builds the playground into one static directory:
//
//   index.html, app.js, app.css    the React app (web/playground/src)
//   lib/                           @rentnerkev/pdf for browsers (web/src),
//   lib/pkg/                       its WebAssembly engine next to it, and
//   fonts/                         the default fonts at ../fonts from lib/
//   examples/                      the example documents as source text
//
// The app keeps `@rentnerkev/pdf` external: the page's import map loads
// lib/ once for the app and for the editor's documents.

const root = fileURLToPath(new URL('../../', import.meta.url))
const playground = resolve(root, 'web/playground')
const wasmPackage = resolve(root, 'web/src/wasm/pkg')
const wasmFiles = ['rentnerpdf_wasm.js', 'rentnerpdf_wasm_bg.wasm'] as const

/** The default output directory (git-ignored). */
export const defaultOutDir = resolve(playground, 'dist')

const failed = (step: string, logs: readonly unknown[]): Error =>
    new Error(
        `Playground build failed (${step}):\n${logs.map(String).join('\n')}`,
    )

const sourceFiles = async (directory: string): Promise<string[]> => {
    const entries = await readdir(directory, {
        recursive: true,
        withFileTypes: true,
    })
    return entries
        .filter((entry) => entry.isFile() && /\.(tsx?|html)$/.test(entry.name))
        .map((entry) => join(entry.parentPath, entry.name))
}

async function buildLibrary(outDir: string): Promise<void> {
    const result = await Bun.build({
        entrypoints: ['index.ts', 'jsx-runtime.ts', 'jsx-dev-runtime.ts'].map(
            (file) => resolve(root, 'web/src', file),
        ),
        outdir: resolve(outDir, 'lib'),
        target: 'browser',
        format: 'esm',
        splitting: true,
        throw: false,
    })
    if (!result.success) throw failed('library', result.logs)
}

async function buildApp(outDir: string): Promise<void> {
    const result = await Bun.build({
        entrypoints: [resolve(playground, 'src/main.tsx')],
        outdir: outDir,
        naming: 'app.[ext]',
        target: 'browser',
        format: 'esm',
        minify: true,
        external: ['@rentnerkev/pdf', '@rentnerkev/pdf/*'],
        define: { 'process.env.NODE_ENV': '"production"' },
        jsx: {
            runtime: 'automatic',
            importSource: 'react',
            development: false,
        },
        throw: false,
    })
    if (!result.success) throw failed('app', result.logs)
}

/** Copies `files` from the directory `from` into the directory `to`. */
async function copyInto(
    from: string,
    files: readonly string[],
    to: string,
): Promise<void> {
    await mkdir(to, { recursive: true })
    await Promise.all(
        files.map((file) => copyFile(resolve(from, file), resolve(to, file))),
    )
}

async function copyStatic(outDir: string): Promise<void> {
    const fonts = resolve(root, 'web/src/fonts')
    const examples = resolve(playground, 'examples')
    const fontFiles = (await readdir(fonts)).filter((file) =>
        /\.(ttf|txt)$/.test(file),
    )
    await Promise.all([
        copyInto(wasmPackage, wasmFiles, resolve(outDir, 'lib/pkg')),
        copyInto(fonts, fontFiles, resolve(outDir, 'fonts')),
        copyInto(
            examples,
            await readdir(examples),
            resolve(outDir, 'examples'),
        ),
        copyInto(playground, ['index.html'], outDir),
    ])
}

/**
 * Builds the playground into `outDir` and returns the paths of the files
 * written, relative to it. Needs the WebAssembly engine from
 * `bun run build:wasm` (or `build:wasm:debug`).
 */
export async function buildPlayground({
    outDir,
}: PlaygroundBuildOptions): Promise<string[]> {
    if (!wasmFiles.every((file) => existsSync(resolve(wasmPackage, file)))) {
        throw new Error(
            'The playground needs the WebAssembly engine: run `bun run build:wasm` (or `bun run build:wasm:debug`) first.',
        )
    }
    const out = resolve(outDir)
    await rm(out, { recursive: true, force: true })
    await mkdir(out, { recursive: true })
    await buildLibrary(out)
    await buildApp(out)
    const sources = await Promise.all(
        [
            ...(await sourceFiles(resolve(playground, 'src'))),
            resolve(playground, 'index.html'),
        ].map((file) => readFile(file, 'utf8')),
    )
    await writeFile(
        resolve(out, 'app.css'),
        await compileCss(resolve(playground, 'src/styles.css'), sources),
    )
    await copyStatic(out)
    const written = await readdir(out, { recursive: true, withFileTypes: true })
    return written
        .filter((entry) => entry.isFile())
        .map((entry) =>
            relative(out, join(entry.parentPath, entry.name)).replaceAll(
                '\\',
                '/',
            ),
        )
        .toSorted()
}
