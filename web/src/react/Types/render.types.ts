import type { ReactNode } from 'react'
import type { PrerenderOptions } from 'react-dom/static'
import type { EncodedMarkup } from '../../engine/Types/backend.types.ts'
import type { PdfEncryption } from '../../engine/Types/encryption.types.ts'
import type { Engine } from '../../engine/Types/engine.types.ts'
import type { EngineInternals } from '../../engine/Types/markup.types.ts'
import type {
    PreviewOptions,
    RenderOptions,
} from '../../engine/Types/render-options.types.ts'
import type { RenderRegistry } from '../registry.ts'

/** Options of `renderToPdf` and `renderToPdfDetailed`. */
export interface RenderToPdfOptions {
    /**
     * The engine to render with, from `createEngine()`. Defaults to the
     * engine `render()` uses, with the options of `configurePdf()` or else
     * the bundled Noto Sans fonts.
     */
    readonly engine?: Engine
    /**
     * Aborts the render (for example a request that was cancelled): the
     * React render, and the engine's work at its next page or paragraph;
     * the promise rejects with an `ABORTED` error.
     */
    readonly signal?: AbortSignal
    /**
     * Fails the render with `ABORTED` when it has not finished after this
     * many milliseconds, React and the engine together, for example when
     * data that `use()` waits for never arrives. The timer keeps the
     * process alive until then.
     */
    readonly timeoutMs?: number
    /**
     * Receives the engine's progress once React has rendered the markup,
     * like `RenderOptions.onProgress`.
     */
    readonly onProgress?: RenderOptions['onProgress']
    /** Receives the warnings of the render, like `RenderOptions.onWarning`. */
    readonly onWarning?: RenderOptions['onWarning']
    /** Draws the boxes of the layout, like `RenderOptions.debugLayout`. */
    readonly debugLayout?: boolean | undefined
    /** Protects the PDF with a password. */
    readonly encryption?: PdfEncryption | undefined
}

/** Options of `renderToPreview`. */
export interface RenderToPreviewOptions
    extends
        Omit<RenderToPdfOptions, 'encryption'>,
        Pick<PreviewOptions, 'request'> {}

/** What a prerender produced: the markup and whether React postponed parts. */
export interface Prerendered {
    readonly markup: Uint8Array
    readonly postponed: boolean
}

/** Renders React elements to markup once all of their data is there. */
export type PrerenderMarkup = (
    node: ReactNode,
    options: PrerenderOptions,
) => Promise<Prerendered>

/** A React render: the markup, its assets and the registry that collected them. */
export interface RenderedMarkup extends EncodedMarkup {
    readonly registry: RenderRegistry
}

/** What a document of React components renders with. */
export interface ElementRenderer {
    readonly prerender: PrerenderMarkup
    /** Called whenever React renders a component of the package. */
    readonly onComponent?: () => void
    /** The engine, opened if it has to be. */
    readonly open: (signal: AbortSignal | undefined) => Promise<EngineInternals>
}
