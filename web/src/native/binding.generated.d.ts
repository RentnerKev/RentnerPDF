// TypeScript declarations for the repository's Node-API addon.

/**
 * Cancels the renders it is passed to: they stop at their next page or
 * paragraph and reject with `ABORTED`; renders still waiting for a render
 * thread stop at once.
 */
export declare class NativeCancelToken {
  constructor()
  cancel(): void
  get cancelled(): boolean
}

/**
 * Receives a render's progress on the event loop: the stage's number
 * (0 read, 1 layout, 2 write, 3 finish, 4 done), the page and the page
 * count (-1 while unknown) and the fraction. Nothing comes during the
 * first 100 ms of a render, then at most one update per 100 ms besides new
 * stages; a render that succeeds reports done before its promise settles.
 */
export type NativeProgress = (stage: number, page: number, pages: number, fraction: number) => void

/**
 * A native engine with its registered fonts and its threads; safe to
 * share between renders until `close()`.
 */
export declare class NativeEngine {
  /**
   * Creates an engine. The first font's family is the default family;
   * `defaultFonts` (the bundled Noto Sans family) serve the families
   * `fonts` does not define. Threads start with the first render.
   */
  constructor(fonts: Array<Uint8Array>, defaultFonts?: Array<Uint8Array> | undefined | null, options?: NativeEngineOptions | undefined | null)
  /**
   * Registers another font for the renders called from now on; renders
   * already called keep their fonts. The default family stays that of
   * the engine's first font.
   */
  registerFont(font: Uint8Array): void
  /**
   * Drops this handle to the engine: later calls fail with
   * `ENGINE_CLOSED`. Renders already called keep the engine alive until
   * they settle (cancel them with their tokens to stop them sooner);
   * then its caches and threads are freed. Closing twice does nothing.
   */
  close(): void
  /** Whether `close()` was called. */
  get closed(): boolean
  /**
   * `INVALID_THEME` warnings for the parts of the theme the engine
   * could not read.
   */
  themeWarnings(): Array<NativeWarning>
  /** The engine's thread count. */
  get threads(): number
  /** Cache sizes and hit counts, and the renders in progress. */
  stats(): NativeEngineStats
  /**
   * Renders UTF-8 IR JSON on the calling thread; `assets` are the
   * buffers image nodes reference by index.
   */
  renderSync(input: Uint8Array, assets?: Array<Uint8Array> | undefined | null): Buffer
  /** Renders like `renderSync` and returns what `renderDetailed` returns. */
  renderDetailedSync(input: Uint8Array, assets?: Array<Uint8Array> | undefined | null): NativeRenderResult
  /**
   * Renders React markup (`@rentnerkev/pdf/react`) on the calling
   * thread; `channel` says which assets hold the columnar channel.
   */
  renderMarkupSync(markup: Uint8Array, assets?: Array<Uint8Array> | undefined | null, channel?: NativeDataChannel | undefined | null): Buffer
  /**
   * Renders UTF-8 IR JSON on the engine's render threads. The input
   * and the assets are copied, because borrowed JavaScript memory is
   * only valid during the call. `progress` receives the render's
   * progress.
   */
  render(input: Uint8Array, assets?: Array<Uint8Array> | undefined | null, cancel?: NativeCancelToken | undefined | null, progress?: NativeProgress | undefined | null): Promise<Buffer>
  /**
   * Renders like `render` and also returns the page count, the
   * warnings and the wrap diagnostics.
   */
  renderDetailed(input: Uint8Array, assets?: Array<Uint8Array> | undefined | null, cancel?: NativeCancelToken | undefined | null, progress?: NativeProgress | undefined | null): Promise<NativeRenderResult>
  /** Renders React markup on the engine's render threads, like `render`. */
  renderMarkup(markup: Uint8Array, assets?: Array<Uint8Array> | undefined | null, channel?: NativeDataChannel | undefined | null, cancel?: NativeCancelToken | undefined | null, progress?: NativeProgress | undefined | null): Promise<Buffer>
  /** Renders React markup like `renderDetailed`. */
  renderMarkupDetailed(markup: Uint8Array, assets?: Array<Uint8Array> | undefined | null, channel?: NativeDataChannel | undefined | null, cancel?: NativeCancelToken | undefined | null, progress?: NativeProgress | undefined | null): Promise<NativeRenderResult>
  /**
   * Renders what a live preview shows on the engine's render threads: the
   * draw list of the pages `request` asks for, or the PDF, as the `pdf` of
   * the result.
   */
  renderPreview(input: Uint8Array, assets: Array<Uint8Array> | undefined | null, request: string, cancel?: NativeCancelToken | undefined | null, progress?: NativeProgress | undefined | null): Promise<NativeRenderResult>
  /** Renders React markup like `renderPreview`. */
  renderMarkupPreview(markup: Uint8Array, assets: Array<Uint8Array> | undefined | null, channel: NativeDataChannel | undefined | null, request: string, cancel?: NativeCancelToken | undefined | null, progress?: NativeProgress | undefined | null): Promise<NativeRenderResult>
  /**
   * Writes a new PDF with pages of an existing one on the engine's render
   * threads. `pages` lists the first page, the last page and the rotation
   * of every entry.
   */
  exportPages(source: Uint8Array, pages: Array<number>, cancel?: NativeCancelToken | undefined | null): Promise<Buffer>
  /**
   * Writes a new PDF with the pages of several others on the engine's
   * render threads. `parts` lists for every part the index of its source,
   * the length of its page selection, which is 0 for all pages, and the
   * entries of the selection like `exportPages`.
   */
  mergePdfs(sources: Array<Uint8Array>, parts: Array<number>, cancel?: NativeCancelToken | undefined | null): Promise<Buffer>
  /**
   * Protects a PDF that this engine wrote with AES-256 on the engine's
   * render threads. `permissions` are the bits of the entry `P`, and
   * `seed` has 32 secure random bytes for this file only.
   */
  encryptPdf(source: Uint8Array, userPassword: string, ownerPassword: string, permissions: number, seed: Uint8Array, cancel?: NativeCancelToken | undefined | null): Promise<Buffer>
  /** Protects a PDF like `encryptPdf` on the calling thread. */
  encryptPdfSync(source: Uint8Array, userPassword: string, ownerPassword: string, permissions: number, seed: Uint8Array): Buffer
  /**
   * Reads the embedded invoice XML of a Factur-X or ZUGFeRD PDF on the
   * engine's render threads; undefined without one.
   */
  getInvoiceFile(source: Uint8Array, cancel?: NativeCancelToken | undefined | null): Promise<NativeInvoiceFile | undefined>
  /**
   * The JSON of the module's `validateXmlInvoice` for an XML string,
   * validated on the engine's threads without waiting for the queued
   * renders. A cancelled validation does not start.
   */
  validateXmlInvoice(xml: string, maxInputBytes: number, maxDepth: number, maxElements: number, maxAttributes: number, cancel?: NativeCancelToken | undefined | null): Promise<string>
}

/** The version of the native RentnerPDF engine, read into `Engine.version`. */
export declare function engineVersion(): string

/**
 * The IR version this engine reads; the TypeScript layer refuses an
 * engine that reads another version than it writes.
 */
export declare function irVersion(): number

/**
 * The IR path of every element of React markup with a `debug` attribute
 * (development builds), so engine errors, warnings and diagnostics can be
 * traced back to components. Invalid markup gives the paths read before
 * the problem.
 */
export declare function markupDebugPaths(markup: Uint8Array): Array<NativeDebugPath>

/** The XML of an electronic invoice inside a PDF. */
export interface NativeInvoiceFile {
  /** Its name in the PDF, for example `factur-x.xml`. */
  name: string
  /** Its bytes; empty if the PDF has them in a damaged form. */
  xml: Buffer
}

/**
 * The JSON of the reading of an invoice's XML (`XmlInvoiceReading`): bytes,
 * or a string when `text` is true. The limits are numbers of at least 0;
 * Infinity lifts one.
 */
export declare function readXmlInvoice(
  xml: Uint8Array | string,
  text: boolean,
  maxInputBytes: number,
  maxDepth: number,
  maxElements: number,
  maxAttributes: number,
): string

/**
 * The JSON of the validation of an invoice's XML (`XmlInvoiceValidation`),
 * with the arguments of `readXmlInvoice`.
 */
export declare function validateXmlInvoice(
  xml: Uint8Array | string,
  text: boolean,
  maxInputBytes: number,
  maxDepth: number,
  maxElements: number,
  maxAttributes: number,
): string

/**
 * Where the columnar channel's buffers are among a markup render's
 * assets (IR `DataChannel`): the cells of data-driven tables.
 */
export interface NativeDataChannel {
  /** Asset index of the text cells (UTF-8). */
  text?: number
  /** Asset index of the text cells' UTF-16 end offsets (`u32` each). */
  ends?: number
  /** Asset index of the number cells (`f64` each). */
  values?: number
}

/**
 * An element of React markup with a `debug` id and the IR path it
 * decoded to.
 */
export interface NativeDebugPath {
  /** IR path, for example `pages[0].children[2]`; `""` for the document. */
  path: string
  /** The element's `debug` attribute. */
  debug: string
}

/** Options for a native engine besides its fonts. */
export interface NativeEngineOptions {
  /** Unknown classes, invalid values and unsupported utilities become errors. */
  strict?: boolean
  /**
   * Approximate memory for decoded images kept between renders; `0`
   * disables the cache. Default: 64 MiB.
   */
  imageCacheBytes?: number
  /**
   * Shaped runs of text kept between renders; `0` disables the cache.
   * Default: 16,384.
   */
  shapedRunsMax?: number
  /**
   * Render threads and the pool size for a render's work units;
   * absent or `0`: one per core. At most 1,024.
   */
  threads?: number
  limits?: NativeLimits
  /** Ordered preferences for registered font families by script and language. */
  fontFallback?: Array<NativeFontFallbackRule>
  /** The app theme on top of the built-in Tailwind theme. */
  theme?: NativeTheme
}

/** Cache numbers and the renders in progress, from `stats()`. */
export interface NativeEngineStats {
  shapedRuns: number
  shapedRunHits: number
  shapedRunMisses: number
  imageCacheBytes: number
  rendersActive: number
  rendersQueued: number
}

export interface NativeFontFallbackRule {
  script: string
  language?: string
  families: Array<string>
}

/**
 * Resource limits (D-14); absent fields keep their defaults, `Infinity`
 * lifts one.
 */
export interface NativeLimits {
  maxInputBytes?: number
  maxPages?: number
  maxNodes?: number
  maxDepth?: number
  maxClassNameBytes?: number
  maxClasses?: number
  maxAssetBytes?: number
  maxImagePixels?: number
  maxTotalImagePixels?: number
  maxLetterheadParseBytes?: number
  maxSvgElements?: number
  maxTextBytes?: number
  maxFontBytes?: number
}

/** The result of `renderDetailed`. */
export interface NativeRenderResult {
  pdf: Buffer
  pageCount: number
  warnings: Array<NativeWarning>
  diagnostics: Array<NativeWrapDiagnostic>
  imageDiagnostics: Array<NativeImageDiagnostic>
}

/** One raster placement, as returned by the native binding. */
export interface NativeImageDiagnostic {
  pageIndex: number
  path: string
  widthPx: number
  heightPx: number
  effectiveDpiX: number
  effectiveDpiY: number
  embeddedBytes: number
  embedding: 'jpeg-pass-through' | 'png-pass-through' | 'decoded'
}

/** An app theme: stylesheets, then variables, in the documented order. */
export interface NativeTheme {
  stylesheets: Array<NativeThemeStylesheet>
  variables: Array<NativeThemeVariable>
  /** Root font size in CSS pixels; 16 when absent. */
  rootFontSize?: number
}

/** One app stylesheet with its scope selectors. */
export interface NativeThemeStylesheet {
  css: string
  scopes: Array<string>
  /** Where the CSS came from, used as the path of its warnings. */
  source?: string
}

/** One JS override, such as `--color-brand: #0f766e`. */
export interface NativeThemeVariable {
  name: string
  value: string
}

/** A warning from `renderDetailed` or `themeWarnings`. */
export interface NativeWarning {
  /** Stable code such as `UNKNOWN_CLASS`. */
  code: string
  message: string
  /** IR path of the node, for example `pages[0].children[2]`. */
  path?: string
  /** The class the warning is about. */
  className?: string
  /** A replacement class ("did you mean"). */
  suggestion?: string
}

/**
 * A wrap diagnostic from `renderDetailed`: why content moved to another
 * page or was forced onto one.
 */
export interface NativeWrapDiagnostic {
  /** Index of the output page, from 0. */
  pageIndex: number
  /** IR path of the node, for example `pages[0].children[2]`. */
  path: string
  /** Stable reason such as `KEEP_WITH_NEXT`. */
  reason: string
  message: string
}
