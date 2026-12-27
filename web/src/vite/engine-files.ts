// The files that the WebAssembly engine loads in a browser. The package
// refers to them by URLs relative to its own modules and hides these from
// Vite with `@vite-ignore`: otherwise Vite would add the files to every app
// that imports a component from the package root. The plugin adds a file only
// to a build whose output still holds the code that loads it.
import { readFileSync } from 'node:fs'
import { basename, posix } from 'node:path'
import { defaultFontFiles } from '../engine/default-fonts.ts'
import { packageRoot } from './client-bundle.ts'
import type {
    EngineFilesPlugin,
    RenderChunkContextLike,
    RenderedChunkLike,
    RenderedCodeLike,
} from './Types/engine-files.types.ts'

/** The files by name, with their paths inside the installed package. */
const engineFiles: ReadonlyMap<string, string> = new Map([
    ...[
        'rentnerpdf_wasm.js',
        'rentnerpdf_wasm_bg.wasm',
        'rentnerpdf_invoice.wasm',
    ].map((name) => [name, `${packageRoot}wasm/pkg/${name}`] as const),
    ...defaultFontFiles.map(
        (name) => [name, `${packageRoot}fonts/${name}`] as const,
    ),
])

/** A URL of the package next to its modules, such as `'../fonts/NotoSans-Bold.ttf'`. */
const packageUrl =
    /(\bnew URL\(\s*(?:\/\*[^*]*\*\/\s*)?)(["'`])\.{1,2}\/[\w/]+\/([\w.-]+)\2/g

/**
 * Emits the engine files that `code` loads and points their URLs to them,
 * relative to the chunk: they hold with every `base` and in workers.
 */
export function renderEngineFiles(
    context: RenderChunkContextLike,
    code: string,
    chunk: RenderedChunkLike,
): RenderedCodeLike | null {
    const rendered = code.replace(
        packageUrl,
        (match, start: string, _quote: string, name: string) => {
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
            return `${start}${JSON.stringify(encodeURI(url))}`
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
        renderChunk(this: RenderChunkContextLike, code, chunk) {
            return renderEngineFiles(this, code, chunk)
        },
    }
}

/**
 * The file of the installed package behind a request of `vite dev`. Vite
 * pre-bundles the package into `cacheDir`, where its URLs lead to nothing.
 */
export function prebundledEngineFile(
    url: string | undefined,
    cacheDir: string,
): string | undefined {
    const path = url?.replace(/[?#].*$/, '')
    return path?.includes(`/${basename(cacheDir)}/`)
        ? engineFiles.get(basename(path))
        : undefined
}
