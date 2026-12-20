import { existsSync } from 'node:fs'
import {
    copyFile,
    mkdir,
    readdir,
    readFile,
    rm,
    writeFile,
} from 'node:fs/promises'
import type { BunPlugin } from 'bun'
import { join, relative, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import {
    engineWasmFiles,
    viewerWasmFiles,
    wasmFiles,
} from '../../.github/scripts/release/packages.ts'
import { compileCss } from './tailwind.ts'
import type { PlaygroundBuildOptions } from './Types/playground.ts'

// Builds the playground into one static directory:
//
//   index.html, app.css     the page and its styles (web/playground/src)
//   lib/main.js             the React app
//   lib/render-worker.js    the Web Worker that renders on WebAssembly
//   lib/index.js, lib/jsx-runtime.js, lib/jsx-dev-runtime.js
//                           @rentnerkev/pdf for the editor's documents
//   lib/chunk-*.js          modules these entries share
//   lib/pkg/                the WebAssembly engine next to the chunks
//   wasm/pkg/               the standalone viewer worker and rasterizer, and
//                           the engine that writes the pages it exports
//   fonts/                  the default fonts at ../fonts from lib/, and in
//                           standard/ the viewer's standard font substitutes
//   examples/               the example documents as source text
//
// One build with code splitting: the app, the worker and the package
// entries share their modules, so the app and the editor's documents
// (which import @rentnerkev/pdf through the page's import map) use one
// instance of the package, and React exists once. Every URL in the build is
// relative, so the directory can be hosted as static files below any path;
// the editor's documents are transpiled in the browser.

const root = fileURLToPath(new URL('../../', import.meta.url))
const playground = resolve(root, 'web/playground')
const wasmPackage = resolve(root, 'web/src/wasm/pkg')

/** The package entries the import map exposes to the editor's documents. */
const libraryEntries = ['index.ts', 'jsx-runtime.ts', 'jsx-dev-runtime.ts']

/** Package specifiers the app and the worker import, built from source. */
const packageSources: Readonly<Record<string, string>> = {
    '@rentnerkev/pdf': 'index.ts',
    '@rentnerkev/pdf/jsx-runtime': 'jsx-runtime.ts',
    '@rentnerkev/pdf/jsx-dev-runtime': 'jsx-dev-runtime.ts',
    '@rentnerkev/pdf/react': 'react.ts',
    '@rentnerkev/pdf/viewer': 'viewer.ts',
}

const packageSource: BunPlugin = {
    name: 'rentnerpdf-source',
    setup(build) {
        build.onResolve(
            { filter: /^@rentnerkev\/pdf(\/[a-z-]+)?$/ },
            ({ path }) => {
                const file = packageSources[path]
                return file === undefined
                    ? undefined
                    : { path: resolve(root, 'web/src', file) }
            },
        )
    },
}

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

async function buildScripts(outDir: string, dev: boolean): Promise<void> {
    const result = await Bun.build({
        entrypoints: [
            ...libraryEntries.map((file) => resolve(root, 'web/src', file)),
            resolve(playground, 'src/main.tsx'),
            resolve(playground, 'src/render-worker.ts'),
        ],
        outdir: resolve(outDir, 'lib'),
        naming: { entry: '[name].[ext]', chunk: 'chunk-[hash].[ext]' },
        target: 'browser',
        format: 'esm',
        splitting: true,
        minify: true,
        plugins: [packageSource],
        define: {
            'process.env.NODE_ENV': '"production"',
            // The development server's code stays out of static builds.
            'process.env.PLAYGROUND_DEV': dev ? '"true"' : '"false"',
        },
        jsx: {
            runtime: 'automatic',
            importSource: 'react',
            development: false,
        },
        throw: false,
    })
    if (!result.success) throw failed('scripts', result.logs)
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
    const standardFonts = resolve(fonts, 'standard')
    const examples = resolve(playground, 'examples')
    const [fontFiles, standardFontFiles, exampleFiles] = await Promise.all([
        readdir(fonts).then((files) =>
            files.filter((file) => /\.(ttf|txt)$/.test(file)),
        ),
        readdir(standardFonts).then((files) =>
            files.filter((file) => file.endsWith('.pfb')),
        ),
        readdir(examples),
    ])
    await Promise.all([
        copyInto(wasmPackage, engineWasmFiles, resolve(outDir, 'lib/pkg')),
        copyInto(
            wasmPackage,
            [...viewerWasmFiles, 'rentnerpdf_wasm_bg.wasm'],
            resolve(outDir, 'wasm/pkg'),
        ),
        copyInto(fonts, fontFiles, resolve(outDir, 'fonts')),
        copyInto(
            standardFonts,
            standardFontFiles,
            resolve(outDir, 'fonts/standard'),
        ),
        copyInto(examples, exampleFiles, resolve(outDir, 'examples')),
        copyInto(playground, ['index.html'], outDir),
    ])
}

/**
 * Builds the playground into `outDir` and returns the paths of the files
 * written, relative to it. Needs the WebAssembly engine from
 * `bun run build:wasm` (or `build:wasm:debug`). `dev` builds for the
 * development server (`bun run playground:dev`).
 */
export async function buildPlayground({
    outDir,
    dev = false,
}: PlaygroundBuildOptions): Promise<string[]> {
    if (!wasmFiles.every((file) => existsSync(resolve(wasmPackage, file)))) {
        throw new Error(
            'The playground needs the WebAssembly engine: run `bun run build:wasm` (or `bun run build:wasm:debug`) first.',
        )
    }
    const out = resolve(outDir)
    await rm(out, { recursive: true, force: true })
    await mkdir(out, { recursive: true })
    const buildCss = async () => {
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
    }
    await Promise.all([buildScripts(out, dev), buildCss(), copyStatic(out)])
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
