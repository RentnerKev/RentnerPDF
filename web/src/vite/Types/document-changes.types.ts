// Structural types for the part of the Vite plugin that follows changes of
// PDF documents, like those in `plugin.types.ts`.
import type { EnvironmentLike } from './environment.types.ts'

/** A module of an environment's module graph. */
export interface ModuleLike {
    /** `null` for a file that is no module, such as one that Tailwind scans. */
    readonly id: string | null
    readonly importers: ReadonlySet<ModuleLike>
    readonly importedModules: ReadonlySet<ModuleLike>
}

/** An environment of `vite dev`, with its modules and its connections. */
export interface DevEnvironmentLike extends EnvironmentLike {
    readonly moduleGraph: {
        getModuleById(id: string): ModuleLike | undefined
    }
    readonly hot: {
        send(message: { readonly type: 'custom'; readonly event: string }): void
    }
}

/** The environments of a development server (Vite 6 and later). */
export type DevEnvironmentsLike = Readonly<Record<string, DevEnvironmentLike>>
