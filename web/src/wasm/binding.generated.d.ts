/* tslint:disable */
/* eslint-disable */

/** The result of `renderDetailed`: plain data, nothing to free. */
export interface RenderResult {
    pdf: Uint8Array;
    pageCount: number;
    warnings: RenderWarning[];
    diagnostics: WrapDiagnostic[];
}

/** Why content moved to another page or was forced onto one. */
export interface WrapDiagnostic {
    /** Index of the output page, from 0. */
    pageIndex: number;
    /** IR path of the node, for example `pages[0].children[2]`. */
    path: string;
    /** Stable reason such as `KEEP_WITH_NEXT`. */
    reason: string;
    message: string;
}

/** Where the columnar channel's buffers are among a markup render's assets. */
export interface DataChannel {
    /** Asset index of the text cells (UTF-8). */
    text?: number;
    /** Asset index of the text cells' UTF-16 end offsets (`u32` each). */
    ends?: number;
    /** Asset index of the number cells (`f64` each). */
    values?: number;
}

/** Cache sizes and hit counts, and the renders in progress. */
export interface EngineStats {
    shapedRuns: number;
    shapedRunHits: number;
    shapedRunMisses: number;
    imageCacheBytes: number;
    rendersActive: number;
    rendersQueued: number;
}

/** An element of React markup with a `debug` id and its IR path. */
export interface DebugPath {
    /** IR path, for example `pages[0].children[2]`; `""` for the document. */
    path: string;
    /** The element's `debug` attribute. */
    debug: string;
}

/** A warning from `renderDetailed` or `themeWarnings`. */
export interface RenderWarning {
    /** Stable code such as `UNKNOWN_CLASS`. */
    code: string;
    message: string;
    /** IR path of the node, for example `pages[0].children[2]`. */
    path?: string;
    /** The class the warning is about. */
    className?: string;
    /** A replacement class ("did you mean"). */
    suggestion?: string;
}



/**
 * An engine with its registered fonts.
 */
export class Engine {
    free(): void;
    [Symbol.dispose](): void;
    /**
     * Creates an engine without fonts; register them with `registerFont`.
     */
    constructor(options?: EngineOptions | null);
    /**
     * Registers a default font (such as the bundled Noto Sans family); it
     * serves its family only while no `registerFont` font defines it.
     */
    registerDefaultFont(data: Uint8Array): void;
    /**
     * Registers a TrueType or OpenType font, also after renders: later
     * renders use it. The family of the engine's first font is the
     * default family; later fonts never change it.
     */
    registerFont(data: Uint8Array): void;
    /**
     * Renders like `render` and also returns the page count, warnings and
     * wrap diagnostics as a plain object.
     */
    renderDetailed(input: Uint8Array, assets?: Uint8Array[] | null): RenderResult;
    /**
     * Renders markup like `renderMarkup` and returns the result like
     * `renderDetailed`.
     */
    renderMarkupDetailed(markup: Uint8Array, assets: Uint8Array[] | null | undefined, channel: DataChannel | undefined): RenderResult;
    /**
     * Renders the markup of the React path (`@rentnerkev/pdf/react`) to PDF
     * bytes; `channel` says which assets hold the columnar channel.
     */
    renderMarkup(markup: Uint8Array, assets: Uint8Array[] | null | undefined, channel: DataChannel | undefined): Uint8Array;
    /**
     * Renders UTF-8 IR JSON to PDF bytes; `assets` are the buffers image
     * nodes reference by index.
     */
    render(input: Uint8Array, assets?: Uint8Array[] | null): Uint8Array;
    /**
     * Cache sizes and hit counts as a plain object, like the Node-API
     * binding's `stats()`; nothing is queued on WebAssembly.
     */
    stats(): EngineStats;
    /**
     * `INVALID_THEME` warnings for the parts of the theme the engine could
     * not read, as plain objects.
     */
    themeWarnings(): RenderWarning[];
    /**
     * Creates an engine with the given (bytes, isDefault) fonts in order.
     */
    static withFonts(options: EngineOptions, fonts: ReadonlyArray<readonly [Uint8Array, boolean]>): Engine;
    /**
     * `limits.maxAssetBytes` of this engine: the most bytes all asset
     * buffers of a render may have together.
     */
    readonly maxAssetBytes: number;
    /**
     * The largest font file this engine accepts, in bytes.
     */
    readonly maxFontBytes: number;
    /**
     * `limits.maxInputBytes` of this engine: the most bytes of IR JSON or
     * markup a render accepts.
     */
    readonly maxInputBytes: number;
}

/**
 * Options for a new [`Engine`] besides its fonts.
 */
export class EngineOptions {
    free(): void;
    [Symbol.dispose](): void;
    /**
     * Adds an ordered list of registered fallback families for a script.
     */
    addFontFallback(script: string, families: string[], language?: string | null): void;
    /**
     * Appends an app stylesheet with its scope selectors; `source` names
     * it in warnings.
     */
    addThemeStylesheet(css: string, scopes: string[], source?: string | null): void;
    /**
     * Appends a JS override such as `--color-brand: #0f766e`; overrides
     * apply after every stylesheet.
     */
    addThemeVariable(name: string, value: string): void;
    constructor();
    /**
     * Sets one resource limit (D-14) by its TypeScript name, such as
     * `maxPages`; `Infinity` lifts it.
     */
    setLimit(name: string, value: number): void;
    /**
     * Approximate memory for decoded images kept between renders; `0`
     * disables the cache. Default: 64 MiB.
     */
    get imageCacheBytes(): number | undefined;
    set imageCacheBytes(value: number | null | undefined);
    /**
     * Root font size of the theme in CSS pixels; 16 when unset.
     */
    get rootFontSize(): number | undefined;
    set rootFontSize(value: number | null | undefined);
    /**
     * Shaped runs of text kept between renders; `0` disables the cache.
     * Default: 16,384.
     */
    get shapedRunsMax(): number | undefined;
    set shapedRunsMax(value: number | null | undefined);
    /**
     * Unknown classes, invalid values and unsupported utilities become
     * `UNSUPPORTED_CLASS` errors.
     */
    strict: boolean;
}

export function __wbg_reset_state(): void;

/**
 * The version of the RentnerPDF engine, read into `Engine.version`.
 */
export function engineVersion(): string;

/**
 * The IR version this engine reads; the TypeScript layer refuses an
 * engine that reads another version than it writes.
 */
export function irVersion(): number;

/**
 * The IR path of every element of React markup with a `debug` attribute
 * (development builds), so engine errors, warnings and diagnostics can be
 * traced back to components. Invalid markup gives the paths read before
 * the problem.
 */
export function markupDebugPaths(markup: Uint8Array): DebugPath[];

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly __wbg_engine_free: (a: number, b: number) => void;
    readonly __wbg_engineoptions_free: (a: number, b: number) => void;
    readonly engineVersion: () => [number, number];
    readonly engine_maxAssetBytes: (a: number) => number;
    readonly engine_maxFontBytes: (a: number) => number;
    readonly engine_maxInputBytes: (a: number) => number;
    readonly engine_new: (a: number) => [number, number, number];
    readonly engine_registerDefaultFont: (a: number, b: any) => [number, number];
    readonly engine_registerFont: (a: number, b: any) => [number, number];
    readonly engine_render: (a: number, b: any, c: number, d: number) => [number, number, number, number];
    readonly engine_renderDetailed: (a: number, b: any, c: number, d: number) => [number, number, number];
    readonly engine_renderMarkup: (a: number, b: any, c: number, d: number, e: any) => [number, number, number, number];
    readonly engine_renderMarkupDetailed: (a: number, b: any, c: number, d: number, e: any) => [number, number, number];
    readonly engine_stats: (a: number) => [number, number, number];
    readonly engine_themeWarnings: (a: number) => [number, number, number];
    readonly engine_withFonts: (a: number, b: any) => [number, number, number];
    readonly engineoptions_addFontFallback: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => void;
    readonly engineoptions_addThemeStylesheet: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => void;
    readonly engineoptions_addThemeVariable: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly engineoptions_imageCacheBytes: (a: number) => number;
    readonly engineoptions_new: () => number;
    readonly engineoptions_rootFontSize: (a: number) => [number, number];
    readonly engineoptions_setLimit: (a: number, b: number, c: number, d: number) => [number, number];
    readonly engineoptions_set_imageCacheBytes: (a: number, b: number) => void;
    readonly engineoptions_set_rootFontSize: (a: number, b: number, c: number) => void;
    readonly engineoptions_set_shapedRunsMax: (a: number, b: number) => void;
    readonly engineoptions_set_strict: (a: number, b: number) => void;
    readonly engineoptions_shapedRunsMax: (a: number) => number;
    readonly engineoptions_strict: (a: number) => number;
    readonly irVersion: () => number;
    readonly markupDebugPaths: (a: any) => [number, number, number];
    readonly __wbindgen_malloc: (a: number, b: number) => number;
    readonly __wbindgen_realloc: (a: number, b: number, c: number, d: number) => number;
    readonly __wbindgen_free: (a: number, b: number, c: number) => void;
    readonly __wbindgen_exn_store: (a: number) => void;
    readonly __externref_table_alloc: () => number;
    readonly __wbindgen_externrefs: WebAssembly.Table;
    readonly __externref_table_dealloc: (a: number) => void;
    readonly __externref_drop_slice: (a: number, b: number) => void;
    readonly __wbindgen_start: () => void;
}

export type SyncInitInput = BufferSource | WebAssembly.Module;

/**
 * Instantiates the given `module`, which can either be bytes or
 * a precompiled `WebAssembly.Module`.
 *
 * @param {{ module: SyncInitInput }} module - Passing `SyncInitInput` directly is deprecated.
 *
 * @returns {InitOutput}
 */
export function initSync(module: { module: SyncInitInput } | SyncInitInput): InitOutput;

/**
 * If `module_or_path` is {RequestInfo} or {URL}, makes a request and
 * for everything else, calls `WebAssembly.instantiate` directly.
 *
 * @param {{ module_or_path: InitInput | Promise<InitInput> }} module_or_path - Passing `InitInput` directly is deprecated.
 *
 * @returns {Promise<InitOutput>}
 */
export default function __wbg_init (module_or_path?: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>): Promise<InitOutput>;
