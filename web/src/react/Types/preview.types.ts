import type { ReactElement, ReactNode } from 'react'
import type { RenderInput } from '../../engine/Types/engine.types.ts'
import type {
    PreviewOptions,
    RenderOptions,
    RenderProgress,
} from '../../engine/Types/render-options.types.ts'
import type {
    PdfBytes,
    RenderResult,
    RenderWarning,
    WrapDiagnostic,
} from '../../engine/Types/render-result.types.ts'

/**
 * A document that the page renders: an element of the React components of
 * `@rentnerkev/pdf/react`, an element of the own JSX runtime, or a document
 * of the factories.
 */
export type PdfDocumentInput = ReactElement | RenderInput

/**
 * What `usePdf` renders with: an engine from `createWorkerEngine()`
 * (keeps the page responsive) or from `createEngine()`.
 */
export interface PdfRenderer {
    renderDetailed(
        input: RenderInput,
        options?: RenderOptions,
    ): Promise<RenderResult>
}

/**
 * What `PdfPreview` renders with: an engine from `createWorkerEngine()`
 * (keeps the page responsive) or from `createEngine()`.
 */
export interface PdfPreviewRenderer {
    renderPreview(
        input: RenderInput,
        options?: PreviewOptions,
    ): Promise<PdfBytes>
}

/**
 * The property `engine`: a renderer, a promise of one, or a function that
 * returns either. The latest function is called when a render starts,
 * so server rendering never creates a worker. Changing just the function
 * does not restart a render. Changing a renderer or promise starts a new one.
 */
export type PdfRendererSource<
    Renderer extends PdfRenderer | PdfPreviewRenderer = PdfRenderer,
> = Renderer | Promise<Renderer> | (() => Renderer | Promise<Renderer>)

export interface UsePdfOptions {
    /**
     * What renders the document. Without it, all documents of the page share
     * one engine in a Web Worker, which starts with the first render and has
     * the fonts, theme and limits of `configurePdf()`. Pass your own, from
     * `createWorkerEngine()`, to use several.
     */
    readonly engine?: PdfRendererSource | undefined
    /**
     * Milliseconds the document has to stay unchanged before it renders,
     * so typing in an editor does not start a render per key. Defaults to
     * 200; `0` renders at once.
     */
    readonly debounceMs?: number
    /**
     * Called when a render fails, with the `error` of the state. The PDF of
     * an earlier document stays.
     */
    readonly onError?: ((error: unknown) => void) | undefined
}

/**
 * `idle`: no document. `rendering`: waiting for `debounceMs` or the
 * engine. `done`: the latest document rendered. `failed`: it failed (see
 * `error`); the PDF of an earlier document stays.
 */
export type PdfStatus = 'idle' | 'rendering' | 'done' | 'failed'

export interface UsePdfState {
    readonly status: PdfStatus
    /** The latest PDF; it stays while a newer document renders or fails. */
    readonly pdf?: PdfBytes
    /**
     * An object URL of `pdf` for an `<iframe>` or a download link, revoked
     * when a newer PDF replaces it, when the document is cleared and on
     * unmount.
     */
    readonly url?: string
    readonly pageCount?: number
    /**
     * The progress of the render while `status` is `rendering`, once the
     * engine reports it (`RenderOptions.onProgress`): at most every 100 ms,
     * and not for renders that finish sooner.
     */
    readonly progress?: RenderProgress
    /** Warnings of the latest PDF. */
    readonly warnings: readonly RenderWarning[]
    /** Wrap diagnostics of the latest PDF. */
    readonly diagnostics: readonly WrapDiagnostic[]
    /**
     * Why the latest document failed (`status: 'failed'`): a
     * `RentnerPdfError` or what a component threw. It stays until a newer
     * document has rendered.
     */
    readonly error?: unknown
}

export interface UsePdfResult {
    readonly state: UsePdfState
}

/** Identifies each completed render, even when the renderer reuses its bytes. */
export interface PdfRenderState extends UsePdfState {
    readonly revision?: symbol
}

/** Applies a change to the state, like React's functional `setState`. */
type PdfStateUpdate = (
    change: (state: PdfRenderState) => PdfRenderState,
) => void

/** The options of a render that the page can stop. */
export interface PdfRenderOptions extends RenderOptions {
    readonly signal: AbortSignal
}

/** What `schedulePdfRender` needs for one document. */
export interface PdfRenderSchedule {
    readonly document: PdfDocumentInput
    /** Read when the render starts. */
    readonly engine: () => PdfRendererSource | undefined
    readonly debounceMs: number
    readonly update: PdfStateUpdate
    readonly onRendered?: () => void
    readonly onError?: (error: unknown) => void
}

/** What a preview shows as long as it has no pages. */
export interface PlaceholderProps {
    /** Shown until there is something to show. Defaults to nothing. */
    readonly fallback?: ReactNode
    /**
     * Shown instead of `fallback` when a render fails before there is
     * something to show, until one succeeds: a node, or a function of the
     * error. Without it, `fallback` stays.
     */
    readonly error?: ReactNode | ((error: unknown) => ReactNode)
}
