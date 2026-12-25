// The development server's API (`bun run playground:dev`), shared by the
// server (scripts/playground) and the page. Static builds have none of it.

/** A message of a failed app file build, located in one of its files. */
export interface AppFileError {
    readonly message: string
    /** The file below the app, for example `src/pdf/invoice.tsx`. */
    readonly file?: string
    /** Line and column count from 1. */
    readonly line?: number
    readonly column?: number
}

/** An application's document file the server previews (`--file`). */
export interface AppFileSummary {
    /** URL-safe name, for example `invoice-tsx`. */
    readonly id: string
    /** The file below its app, for example `src/pdf/invoice.tsx`. */
    readonly file: string
    /** Counts the builds; a new build gets a new module URL. */
    readonly version: number
}

/** `GET /api/app-files/<id>`: the latest build of an app file. */
export type AppFileBuild = AppFileSummary & {
    /**
     * The app's source files in the bundle, readable as source; for a
     * failed build, those it read.
     */
    readonly files: readonly string[]
} & (
        | {
              readonly ok: true
              /** The bundled module; `@rentnerkev/pdf` stays a bare import. */
              readonly module: string
          }
        | { readonly ok: false; readonly errors: readonly AppFileError[] }
    )

/** The events of `GET /api/events` (server-sent events) by name. */
export interface DevEvents {
    /** The playground was rebuilt; the page reloads. */
    readonly reload: Record<string, never>
    /** Rebuilding the playground failed; the page keeps running. */
    readonly 'build-failed': { readonly message: string }
    /** An app file or one of its imports changed and was rebuilt. */
    readonly 'app-file': { readonly id: string; readonly version: number }
}

export type DevEventName = keyof DevEvents
