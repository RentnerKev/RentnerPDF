import type { EngineOptions } from './engine.types.ts'

/**
 * What `configurePdf()` takes: the options of `createEngine()`, or a function
 * that returns them, for example to read font files. The function runs with
 * the first render, and again with the next one if it fails.
 */
export type PdfConfig =
    EngineOptions | (() => EngineOptions | Promise<EngineOptions>)

/** One engine and the configuration that it has. */
export interface ConfiguredEngine<Engine> {
    readonly config: PdfConfig | undefined
    readonly engine: Promise<Engine>
}
