import type { XmlInvoiceThreadValidator } from '../../invoice/Types/xml-invoice-reader.types.ts'
import type { BackendTheme } from '../../theme/Types/theme.types.ts'
import type { DataChannel } from './channel.types.ts'
import type { FontFallbackRule } from './engine.types.ts'
import type { Limits } from './limits.types.ts'
import type { EngineStats } from './render-options.types.ts'
import type { ImageDiagnostic, RenderWarning } from './render-result.types.ts'

/** The engine implementations: the Node-API addon or the WebAssembly build. */
export type BackendName = 'native' | 'wasm'

/**
 * Which backend `createEngine` uses. `auto` takes the native addon when it
 * loads for this platform and falls back to WebAssembly.
 */
export type BackendChoice = 'auto' | BackendName

/** A document as it crosses into the engine (D-06). */
export interface EncodedDocument {
    /** UTF-8 IR JSON; image nodes reference assets by index. */
    readonly ir: Uint8Array
    /** Asset buffers (image bytes) in index order. */
    readonly assets: Uint8Array[]
}

/**
 * A document rendered by React (`@rentnerkev/pdf/react`) as it crosses into
 * the engine: the `rpdf-*` markup, the asset buffers it references by index
 * and where the columnar channel of its data tables is among them.
 */
export interface EncodedMarkup {
    /** UTF-8 markup from `react-dom/static`. */
    readonly markup: Uint8Array
    readonly assets: Uint8Array[]
    readonly channel?: DataChannel
}

/** The invoice file of a PDF as the engine returns it. */
export interface BackendInvoiceFile {
    readonly name: string
    readonly xml: Uint8Array
}

/** An element of rendered markup with a `debug` id and the IR path it became. */
export interface BackendDebugPath {
    readonly path: string
    readonly debug: string
}

/** A warning as both bindings return it; absent fields are left out. */
export interface BackendWarning {
    readonly code: string
    readonly message: string
    readonly path?: string
    readonly className?: string
    readonly suggestion?: string
}

/** A wrap diagnostic as both bindings return it. */
export interface BackendWrapDiagnostic {
    readonly pageIndex: number
    readonly path: string
    readonly reason: string
    readonly message: string
}

export interface BackendImageDiagnostic extends Omit<
    ImageDiagnostic,
    'source' | 'embedding'
> {
    readonly embedding: string
}

/** A `renderDetailed` result as both bindings return it. */
export interface BackendRenderResult {
    readonly pdf: Uint8Array
    readonly pageCount: number
    readonly warnings: readonly BackendWarning[]
    readonly diagnostics: readonly BackendWrapDiagnostic[]
    readonly imageDiagnostics?: readonly BackendImageDiagnostic[]
}

/** A checked `PdfEncryption` as it crosses into the engine. */
export interface BackendEncryption {
    /** Prepared with SASLprep; empty for a PDF that opens without one. */
    readonly userPassword: string
    readonly ownerPassword: string
    /** The bits of the entry `P` that are set. */
    readonly permissions: number
}

/**
 * Receives a render's progress from either binding: the stage's number
 * (0 `read`, 1 `layout`, 2 `write`, 3 `finish`, 4 `done`), the page and the
 * page count (-1 while unknown) and the fraction. Both bindings pass on at
 * most one update per 100 ms besides new stages (`progress.ts`).
 */
export type BackendProgress = (
    stage: number,
    page: number,
    pages: number,
    fraction: number,
) => void

/**
 * An engine of one backend with its fonts registered. A `signal` cancels a
 * native render while it runs; the WebAssembly backend renders
 * synchronously and leaves signals to the caller. A `progress` callback
 * receives the render's progress; backends of older engines report none.
 */
export interface Backend {
    readonly name: BackendName
    /** The engine's version (`rentnerpdf::engine_version`). */
    readonly version: string
    /** `INVALID_THEME` warnings for the parts of the theme the engine could not read. */
    readonly themeWarnings: readonly BackendWarning[]
    /** The engine's thread count; 1 on WebAssembly. */
    readonly threads: number
    render(
        this: void,
        document: EncodedDocument,
        signal?: AbortSignal,
        progress?: BackendProgress,
    ): Promise<Uint8Array>
    renderDetailed(
        this: void,
        document: EncodedDocument,
        signal?: AbortSignal,
        progress?: BackendProgress,
    ): Promise<BackendRenderResult>
    renderSync(this: void, document: EncodedDocument): Uint8Array
    renderDetailedSync(
        this: void,
        document: EncodedDocument,
    ): BackendRenderResult
    renderMarkup(
        document: EncodedMarkup,
        signal?: AbortSignal,
        progress?: BackendProgress,
    ): Promise<Uint8Array>
    renderMarkupDetailed(
        document: EncodedMarkup,
        signal?: AbortSignal,
        progress?: BackendProgress,
    ): Promise<BackendRenderResult>
    /**
     * What a live preview shows, as the `pdf` of the result: the draw list
     * of the pages `request` asks for, or the PDF
     * (`rentnerpdf::Engine::render_preview_detailed`).
     */
    renderPreview(
        this: void,
        document: EncodedDocument,
        request: string,
        signal?: AbortSignal,
        progress?: BackendProgress,
    ): Promise<BackendRenderResult>
    renderMarkupPreview(
        document: EncodedMarkup,
        request: string,
        signal?: AbortSignal,
        progress?: BackendProgress,
    ): Promise<BackendRenderResult>
    /**
     * The PDF of the pages that `pages` lists as the first page, the last
     * page and the rotation of every entry.
     */
    exportPages(
        source: Uint8Array,
        pages: number[],
        signal?: AbortSignal,
    ): Promise<Uint8Array>
    /**
     * One PDF with the pages of `sources`. `parts` lists for every part the
     * index of its source, the number of entries of its selection (0 for all
     * pages) and these entries like `exportPages`.
     */
    mergePdfs(
        sources: Uint8Array[],
        parts: number[],
        signal?: AbortSignal,
    ): Promise<Uint8Array>
    /**
     * `source`, which this engine wrote, protected with AES-256 and random
     * keys of its own (`rentnerpdf::Engine::encrypt_pdf`).
     */
    encryptPdf(
        this: void,
        source: Uint8Array,
        encryption: BackendEncryption,
        signal?: AbortSignal,
    ): Promise<Uint8Array>
    encryptPdfSync(
        this: void,
        source: Uint8Array,
        encryption: BackendEncryption,
    ): Uint8Array
    /**
     * The embedded invoice XML of a PDF, undefined without one
     * (`rentnerpdf::Engine::invoice_file`).
     */
    getInvoiceFile(
        source: Uint8Array,
        signal?: AbortSignal,
    ): Promise<BackendInvoiceFile | undefined>
    /**
     * Validates the XML that an output wrote for an invoice on the engine's
     * threads; absent on WebAssembly, which has none.
     */
    readonly validateXmlInvoice?: XmlInvoiceThreadValidator
    /** The IR paths of the markup's elements that carry a `debug` id. */
    markupDebugPaths(markup: Uint8Array): readonly BackendDebugPath[]
    stats(): EngineStats
    /**
     * Registers a font for the renders called from now on; renders already
     * called keep their fonts.
     */
    registerFont(font: Uint8Array): void
    /**
     * Releases the engine (the native handle, the WebAssembly instance).
     * Called once, after every render has settled; nothing is called after.
     */
    close(): void
}

/** A prepared copy whose family array can cross either binding. */
type PreparedFontFallbackRule = Omit<FontFallbackRule, 'families'> & {
    readonly families: string[]
}

/** What every backend needs to create its engine. */
export interface BackendOptions {
    readonly fonts: readonly Uint8Array[]
    readonly defaultFonts: readonly Uint8Array[]
    readonly fontFallback?: PreparedFontFallbackRule[] | undefined
    readonly strict: boolean
    /** `EngineOptions.cache.imageBytesMax`; `undefined` keeps the default. */
    readonly imageCacheBytes: number | undefined
    /** `EngineOptions.cache.shapedRunsMax`; `undefined` keeps the default. */
    readonly shapedRunsMax?: number | undefined
    /** `EngineOptions.threads`; `undefined` takes one per core. */
    readonly threads?: number | undefined
    /** `EngineOptions.limits`, validated; `Infinity` lifts a limit. */
    readonly limits?: Limits | undefined
    /** `EngineOptions.theme` and `rootFontSize`; `undefined` keeps the built-in theme. */
    readonly theme?: BackendTheme | undefined
}

/**
 * The backend options of `EngineOptions`, validated, without the default
 * fonts: each realm (the page, or a Web Worker) reads those itself. Plain
 * data that `postMessage` can clone.
 */
export type BackendSettings = Omit<BackendOptions, 'defaultFonts'>

/** A font of `EngineOptions.fonts`: its bytes, or where to read them. */
export type FontFile = Uint8Array | string | URL

/** `EngineOptions` checked and converted before an engine exists. */
export interface PreparedEngineOptions {
    /** The own fonts, some of them still to be read. */
    readonly fonts: readonly FontFile[]
    readonly settings: Omit<BackendSettings, 'fonts'>
    /** Whether the bundled Noto Sans fonts are registered (`defaultFont`). */
    readonly defaultFont: boolean
    /** `assetBaseUrl` as an absolute directory URL; `undefined`: the package's files. */
    readonly assetBaseUrl: string | undefined
    /** `INVALID_THEME` warnings found while collecting the theme's stylesheets. */
    readonly themeWarnings: readonly RenderWarning[]
}
