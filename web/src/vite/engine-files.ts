// The files that the WebAssembly engine loads in a browser. The package
// refers to them by URLs relative to its own modules and hides these from
// Vite with `@vite-ignore`: otherwise Vite would add the files to every app
// that imports a component from the package root. The plugin adds a file only
// to a build whose output still holds the code that loads it.
import { readFileSync } from 'node:fs'
import { posix } from 'node:path'
import { defaultFontFiles } from '../engine/default-font-urls.ts'
import { dictionaryFiles } from '../wasm/dictionaries.ts'
import { packageModulePath, packageRoot } from './client-bundle.ts'
import type {
    DevServerLike,
    EngineFilesPlugin,
    RenderChunkContextLike,
    RenderedChunkLike,
    TransformedCodeLike,
} from './Types/engine-files.types.ts'

/** The files by name, with their paths inside the installed package. */
const engineFiles: ReadonlyMap<string, string> = new Map([
    ...[
        'rentnerpdf_wasm.js',
        'rentnerpdf_wasm_bg.wasm',
        'rentnerpdf_browser.wasm',
        ...dictionaryFiles,
        'rentnerpdf_invoice.wasm',
        'rentnerpdf_worker.js',
    ].map((name) => [name, `${packageRoot}wasm/pkg/${name}`] as const),
    ...defaultFontFiles.map(
        (name) => [name, `${packageRoot}fonts/${name}`] as const,
    ),
])

/** A URL next to a module of the package, hidden from Vite. */
const hiddenUrl =
    /(\/\* @vite-ignore \*\/\s*)(['"])\.{1,2}\/[\w/]+\/([\w.-]+)\2/g

/** Such a URL until the chunk that loads it is rendered. */
const markedUrl = /(["'`])rentnerpdf-engine-file:([\w.-]+)\1/g

/**
 * Marks the engine files that a module of the package loads. Modules of the
 * app and of other packages stay as they are, whatever URLs they use.
 */
export function markEngineFiles(
    code: string,
    id: string,
): TransformedCodeLike | null {
    if (packageModulePath(id) === undefined) return null
    const marked = code.replace(
        hiddenUrl,
        (match, start: string, _quote: string, name: string) =>
            engineFiles.has(name)
                ? `${start}'rentnerpdf-engine-file:${name}'`
                : match,
    )
    return marked === code ? null : { code: marked, map: null }
}

/**
 * Emits the marked files that are left in `code` and points their URLs to
 * them, relative to the chunk: they hold with every `base` and in workers.
 */
export function renderEngineFiles(
    context: RenderChunkContextLike,
    code: string,
    chunk: RenderedChunkLike,
): TransformedCodeLike | null {
    const rendered = code.replace(
        markedUrl,
        (match, _quote: string, name: string) => {
            const file = engineFiles.get(name)
            if (file === undefined) return match
            const reference = context.emitFile({
                type: 'asset',
                name,
                source: readFileSync(file),
            })
            const url = posix.relative(
                posix.dirname(chunk.fileName),
                context.getFileName(reference),
            )
            return JSON.stringify(encodeURI(url))
        },
    )
    return rendered === code ? null : { code: rendered, map: null }
}

/**
 * The plugin for worker bundles, which Vite builds without the plugins of
 * the app: the engine runs in a worker.
 */
export function workerEngineFiles(): EngineFilesPlugin {
    return {
        name: 'rentnerpdf:engine-files',
        enforce: 'pre',
        transform: markEngineFiles,
        renderChunk(this: RenderChunkContextLike, code, chunk) {
            return renderEngineFiles(this, code, chunk)
        },
    }
}

function encodedPath(path: string): string {
    return encodeURI(path).replace(/[?#]/g, encodeURIComponent)
}

function decodedPath(url: string): string | undefined {
    try {
        return decodeURIComponent(url.split(/[?#]/, 1)[0] ?? '')
    } catch {
        return undefined
    }
}

/**
 * The URL of the file in the installed package for a request of `vite dev`,
 * or `undefined` for other requests. Vite pre-bundles the package into
 * `cacheDir`, where its URLs lead to nothing.
 */
export function servedEngineFile(
    url: string,
    { base, root, cacheDir }: DevServerLike['config'],
): string | undefined {
    const files = `${posix.join(base, '@fs')}/`
    const cache = cacheDir.startsWith(`${root}/`)
        ? posix.join(base, cacheDir.slice(root.length))
        : posix.join(files, cacheDir)
    const path = decodedPath(url)
    if (path === undefined || !path.startsWith(`${cache}/`)) return undefined
    const file = engineFiles.get(posix.basename(path))
    return file && encodedPath(posix.join(files, file))
}
