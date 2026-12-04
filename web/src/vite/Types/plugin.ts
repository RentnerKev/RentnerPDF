// Structural types for the Vite plugin: the package depends on neither Vite
// nor Nitro, so it declares only the parts it uses. Vite and Nitro accept
// these objects as their own plugin and module types.

/** The part of Nitro's options the module changes. */
export interface NitroOptionsLike {
    rootDir?: string
    traceDeps?: (string | RegExp)[]
}

/** The part of a Nitro instance the module receives. */
export interface NitroLike {
    readonly options: NitroOptionsLike
}

/** A Nitro module; Nitro 3 installs the `nitro` property of Vite plugins. */
export interface RentnerPdfNitroModule {
    readonly name: string
    setup(nitro: NitroLike): void
}

/** The part of Vite's resolved config the plugin reads. */
export interface ResolvedConfigLike {
    readonly command: 'build' | 'serve'
    /** The project root; error messages name modules relative to it. */
    readonly root?: string
    /** Set in the config of worker bundles (`worker.plugins`). */
    readonly isWorker?: boolean
    /** Before the environment API: `build.ssr` marks server builds. */
    readonly build?: { readonly ssr?: boolean | string }
}

/** The environment of a plugin hook (Vite 6 and later). */
export interface EnvironmentLike {
    readonly config: { readonly consumer?: 'client' | 'server' }
}

/** The part of Vite's plugin context `resolveId` uses. */
export interface ResolveContextLike {
    readonly environment?: EnvironmentLike
    error(message: string): never
}

/** A module of a generated chunk: its code after tree shaking. */
export interface RenderedModuleLike {
    /** The length of the module's code in the chunk; `0` when tree shaking dropped it. */
    readonly renderedLength: number
    /** The module's exports that the bundle uses. */
    readonly renderedExports?: readonly string[]
}

/** A file of the generated bundle: a chunk with its modules, or an asset. */
export type OutputFileLike =
    | {
          readonly type: 'chunk'
          readonly fileName: string
          readonly modules: Readonly<Record<string, RenderedModuleLike>>
      }
    | { readonly type: 'asset'; readonly fileName: string }

/** The generated bundle, by file name. */
export type OutputBundleLike = Readonly<Record<string, OutputFileLike>>

/** The part of a module's information the bundle check reads. */
export interface ModuleInfoLike {
    /** The module's code before tree shaking; `null` when not loaded. */
    readonly code?: string | null
    readonly importers: readonly string[]
    readonly dynamicImporters: readonly string[]
}

/** The part of Vite's (Rolldown's) plugin context `generateBundle` uses. */
export interface BundleContextLike {
    readonly environment?: EnvironmentLike
    getModuleInfo(id: string): ModuleInfoLike | null
    error(message: string): never
}

/** Options of `rentnerPdf()`. */
export interface RentnerPdfViteOptions {
    /**
     * `'error'` (default) fails client builds whose bundle keeps the engine
     * (`createEngine()`, `render()`, `renderToPdf()`) after tree shaking;
     * components, factories, `usePdf()`, `<PdfPreview>` and the worker
     * client stay allowed. `'allow'` lets the engine in, for rendering on
     * WebAssembly in the browser. `@rentnerkev/pdf/node` and
     * `@rentnerkev/pdf/ai` always fail.
     */
    readonly client?: 'error' | 'allow'
}

/** The Vite plugin `rentnerPdf()` returns. */
export interface RentnerPdfVitePlugin {
    readonly name: 'rentnerpdf'
    readonly enforce: 'pre'
    readonly nitro: RentnerPdfNitroModule
    configResolved(config: ResolvedConfigLike): void
    resolveId(
        this: ResolveContextLike,
        source: string,
        importer: string | undefined,
        options?: { readonly ssr?: boolean },
    ): null
    generateBundle(
        this: BundleContextLike,
        options: unknown,
        bundle: OutputBundleLike,
    ): void
}
