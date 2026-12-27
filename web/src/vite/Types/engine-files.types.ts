// Structural types for the engine files of the Vite plugin, like those in
// `plugin.types.ts`: only the parts of Vite's, Rollup's and Rolldown's types
// that it uses.
import type { DevEnvironmentsLike } from './document-changes.types.ts'
import type { EnvironmentLike } from './environment.types.ts'

/** The chunk that `renderChunk` renders. */
export interface RenderedChunkLike {
    readonly fileName: string
}

/** Code after `transform` or `renderChunk`; `map: null` keeps its source map. */
export interface TransformedCodeLike {
    readonly code: string
    readonly map: null
}

/** The part of the plugin context that `renderChunk` uses. */
export interface RenderChunkContextLike {
    readonly environment?: EnvironmentLike
    emitFile(file: {
        readonly type: 'asset'
        readonly name: string
        readonly source: Uint8Array
    }): string
    getFileName(reference: string): string
}

/** The plugin that adds the engine files to worker bundles. */
export interface EngineFilesPlugin {
    readonly name: 'rentnerpdf:engine-files'
    readonly enforce: 'pre'
    transform(code: string, id: string): TransformedCodeLike | null
    renderChunk(
        this: RenderChunkContextLike,
        code: string,
        chunk: RenderedChunkLike,
    ): TransformedCodeLike | null
}

/** The part of Vite's development server that the plugin uses. */
export interface DevServerLike {
    readonly config: {
        readonly base: string
        readonly root: string
        readonly cacheDir: string
    }
    /** Vite 6 and later. */
    readonly environments?: DevEnvironmentsLike
    readonly middlewares: {
        use(
            handler: (
                request: { url?: string | undefined },
                response: unknown,
                next: () => void,
            ) => void,
        ): unknown
    }
}
