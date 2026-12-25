import type { BuildArtifact } from 'bun'
import type {
    AppFileBuild,
    AppFileSummary,
    DevEventName,
    DevEvents,
} from '../../../web/playground/src/lib/dev/Types/dev-server.types.ts'

/** A stylesheet Tailwind's `compile()` loads for an `@import`. */
export interface Stylesheet {
    path: string
    base: string
    content: string
}

/** The part of `tailwindcss`'s `compile()` the playground build uses. */
export type TailwindCompile = (
    css: string,
    options: {
        base: string
        loadStylesheet: (id: string, base: string) => Promise<Stylesheet>
    },
) => Promise<{
    sources: { base: string; pattern: string; negated: boolean }[]
    build: (candidates: string[]) => string
}>

/** What `Bun.build` reports for a failed build (a `BuildMessage`). */
export interface BuildMessageLike {
    readonly message?: unknown
    readonly position?: {
        readonly file?: unknown
        /** From 1; 0 when the message has no position. */
        readonly line?: unknown
        /** From 1. */
        readonly column?: unknown
    } | null
}

export interface PlaygroundBuildOptions {
    /** Output directory; emptied first. */
    readonly outDir: string
    /**
     * Build for `bun run playground:dev`: the page listens to the
     * development server's events and offers its app files.
     */
    readonly dev?: boolean
}

export interface WatchOptions {
    /** Rebuilds the playground; its errors are the caller's to report. */
    readonly rebuild: () => Promise<void>
    /** Quiet time after the last change before rebuilding; default 150 ms. */
    readonly delayMs?: number
}

/** The server-sent events of the development server (`GET /api/events`). */
export interface DevEventStream {
    /** A new connection; it ends when `signal` aborts. */
    readonly response: (signal: AbortSignal) => Response
    readonly send: <Name extends DevEventName>(
        name: Name,
        data: DevEvents[Name],
    ) => void
    /** Open connections. */
    readonly size: number
    readonly close: () => void
}

export interface AppFilesOptions {
    /** The app's document files, as given to `--file`. */
    readonly files: readonly string[]
    /** Called after a change on disk was rebuilt. */
    readonly onChange?: (id: string, version: number) => void
    /** Quiet time after the last change before rebuilding; default 100 ms. */
    readonly delayMs?: number
}

/** The app files the development server previews. */
export interface AppFiles {
    readonly list: () => AppFileSummary[]
    /** The latest build of an app file; `undefined` for an unknown id. */
    readonly build: (id: string) => Promise<AppFileBuild | undefined>
    /**
     * A file (`module.js`, assets) of the latest build or of the one before
     * it, which the page may still load while the next build runs.
     */
    readonly artifact: (
        id: string,
        version: number,
        name: string,
    ) => Promise<BuildArtifact | undefined>
    /** The path on disk of a source file in the latest build's bundle. */
    readonly sourcePath: (
        id: string,
        file: string,
    ) => Promise<string | undefined>
    readonly close: () => void
}

export interface ServeOptions {
    /** The built playground (`buildPlayground`'s `outDir`). */
    readonly dir: string
    readonly port: number
    /** The development server's API: events and app files. */
    readonly dev?: {
        readonly events: DevEventStream
        readonly appFiles?: AppFiles
    }
}
