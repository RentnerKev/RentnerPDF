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
) => Promise<{ build: (candidates: string[]) => string }>

/** What Bun's transpiler throws for a syntax error (a `BuildMessage`). */
export interface BuildMessageLike {
    readonly message?: unknown
    readonly position?: { readonly line?: unknown; readonly column?: unknown }
}

export interface PlaygroundBuildOptions {
    /** Output directory; emptied first. */
    readonly outDir: string
}

export interface WatchOptions {
    /** Rebuilds the playground; its errors are the caller's to report. */
    readonly rebuild: () => Promise<void>
    /** Quiet time after the last change before rebuilding; default 150 ms. */
    readonly delayMs?: number
}

export interface ServeOptions {
    /** The built playground (`buildPlayground`'s `outDir`). */
    readonly dir: string
    readonly port: number
}
