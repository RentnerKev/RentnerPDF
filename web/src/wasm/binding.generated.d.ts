/* tslint:disable */
/* eslint-disable */

/** Supplies one fixed byte view at a time, in the order requested by the engine. */
export interface WasmBufferSource {
    read(index: number): Uint8Array;
}

/** Collects detailed rendering values and theme warnings in TypeScript. */
export interface WasmRenderReport {
    pages(count: number): void;
    warning(code: string, message: string, path: string | undefined, className: string | undefined, suggestion: string | undefined): void;
    diagnostic(pageIndex: number, path: string, reason: string, message: string): void;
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
    registerDefaultFont(data: Uint8Array | number[]): void;
    /**
     * Registers a TrueType or OpenType font, also after renders: later
     * renders use it. The family of the engine's first font is the
     * default family; later fonts never change it.
     */
    registerFont(data: Uint8Array | number[]): void;
    /**
     * Renders like `render` and reports the page count, warnings and diagnostics.
     */
    renderDetailed(lengths: Uint32Array | number[], buffers: WasmBufferSource, report: WasmRenderReport): Uint8Array;
    /**
     * Renders markup with the same reporting as `renderDetailed`.
     */
    renderMarkupDetailed(lengths: Uint32Array | number[], buffers: WasmBufferSource, channel: Float64Array | number[] | null | undefined, report: WasmRenderReport): Uint8Array;
    /**
     * Renders the markup of the React path (`@rentnerkev/pdf/react`) to PDF
     * bytes; `channel` says which assets hold the columnar channel.
     */
    renderMarkup(lengths: Uint32Array | number[], buffers: WasmBufferSource, channel?: Float64Array | number[] | null): Uint8Array;
    /**
     * Renders UTF-8 IR JSON followed by its assets in index order.
     */
    render(lengths: Uint32Array | number[], buffers: WasmBufferSource): Uint8Array;
    /**
     * Shaped run count, hits, misses, image cache bytes, active and queued renders.
     */
    stats(): Float64Array;
    /**
     * `INVALID_THEME` warnings for the parts of the theme the engine could
     * not read.
     */
    themeWarnings(report: WasmRenderReport): void;
    /**
     * Requests and parses one font at a time in registration order. Each
     * flag indicates whether the corresponding font is a default face.
     */
    static withFonts(options: EngineOptions, defaults: Uint8Array | number[], buffers: WasmBufferSource): Engine;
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
 * An owned engine error consumed by the TypeScript adapter.
 */
export class EngineFailure {
    private constructor();
    free(): void;
    [Symbol.dispose](): void;
    /**
     * Alternating detail names and values.
     */
    details(): string[];
    readonly code: string;
    readonly display: string;
    readonly message: string;
    readonly path: string | undefined;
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
     * The font size limit used before the adapter supplies a font buffer.
     */
    readonly maxFontBytes: number;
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
export function markupDebugPaths(length: number, buffers: WasmBufferSource): string[];

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly __wbg_engine_free: (a: number, b: number) => void;
    readonly __wbg_enginefailure_free: (a: number, b: number) => void;
    readonly __wbg_engineoptions_free: (a: number, b: number) => void;
    readonly engineVersion: () => [number, number];
    readonly engine_maxAssetBytes: (a: number) => number;
    readonly engine_maxFontBytes: (a: number) => number;
    readonly engine_maxInputBytes: (a: number) => number;
    readonly engine_new: (a: number) => [number, number, number];
    readonly engine_registerDefaultFont: (a: number, b: number, c: number) => [number, number];
    readonly engine_registerFont: (a: number, b: number, c: number) => [number, number];
    readonly engine_render: (a: number, b: number, c: number, d: any) => [number, number, number, number];
    readonly engine_renderDetailed: (a: number, b: number, c: number, d: any, e: any) => [number, number, number, number];
    readonly engine_renderMarkup: (a: number, b: number, c: number, d: any, e: number, f: number) => [number, number, number, number];
    readonly engine_renderMarkupDetailed: (a: number, b: number, c: number, d: any, e: number, f: number, g: any) => [number, number, number, number];
    readonly engine_stats: (a: number) => [number, number];
    readonly engine_themeWarnings: (a: number, b: any) => [number, number];
    readonly engine_withFonts: (a: number, b: number, c: number, d: any) => [number, number, number];
    readonly enginefailure_code: (a: number) => [number, number];
    readonly enginefailure_details: (a: number) => [number, number];
    readonly enginefailure_display: (a: number) => [number, number];
    readonly enginefailure_message: (a: number) => [number, number];
    readonly enginefailure_path: (a: number) => [number, number];
    readonly engineoptions_addFontFallback: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => void;
    readonly engineoptions_addThemeStylesheet: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => void;
    readonly engineoptions_addThemeVariable: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly engineoptions_imageCacheBytes: (a: number) => number;
    readonly engineoptions_maxFontBytes: (a: number) => number;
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
    readonly markupDebugPaths: (a: number, b: any) => [number, number, number, number];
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
