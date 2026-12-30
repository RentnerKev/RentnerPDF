import type { EngineOptions } from './engine.types.ts'

/** What `configurePdf()` sets: the options of `createEngine()` and `browser`. */
export interface PdfSettings extends EngineOptions {
    /**
     * Options for the browser, which win over the others there: for
     * `usePdf()`, `<PdfPreview>` and `<PdfDownload>`, and for `render()` in a
     * page. Fonts are paths on the server of the page, such as
     * `/fonts/Brand.woff2`. The server ignores them.
     */
    readonly browser?: Omit<EngineOptions, 'backend' | 'threads'>
}

/**
 * What `configurePdf()` takes: the options, or a function that returns them.
 * The function runs with the first render, and again with the next one if it
 * fails.
 */
export type PdfConfig = PdfSettings | (() => PdfSettings | Promise<PdfSettings>)

/** What one call of `configurePdf()` set, an object of its own for each call. */
export interface CurrentConfig {
    readonly config: PdfConfig
}

/** One engine and the configuration that it has. */
export interface ConfiguredEngine<Engine> {
    readonly config: CurrentConfig | undefined
    readonly engine: Promise<Engine>
}
