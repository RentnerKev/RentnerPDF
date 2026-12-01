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
}

/** The part of Vite's plugin context `resolveId` uses. */
export interface ResolveContextLike {
    readonly environment?: {
        readonly config: { readonly consumer?: 'client' | 'server' }
    }
    error(message: string): never
}

/** Options of `rentnerPdf()`. */
export interface RentnerPdfViteOptions {
    /**
     * `'error'` (default) fails client builds that import `@rentnerkev/pdf`
     * or `@rentnerkev/pdf/react`; `'allow'` lets them in, for rendering on
     * WebAssembly in the browser. `@rentnerkev/pdf/node` always fails.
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
}
