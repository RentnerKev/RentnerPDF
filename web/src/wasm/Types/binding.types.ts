// What the engine and the TypeScript around its WebAssembly module exchange.
import type {
    BackendDebugPath,
    BackendEncryption,
    BackendImageDiagnostic,
    BackendInvoiceFile,
    BackendProgress,
    BackendRenderResult,
    BackendWarning,
} from '../../engine/Types/backend.types.ts'
import type { DataChannel } from '../../engine/Types/channel.types.ts'
import type { EngineStats } from '../../engine/Types/render-options.types.ts'
import type { EngineOptions } from '../abi.ts'

/**
 * Supplies one fixed byte view at a time, in the order requested by the
 * engine, and receives a render's progress while it runs.
 */
export interface WasmBufferSource {
    read(index: number): Uint8Array
    readonly progress?: BackendProgress | undefined
}

export interface InitOutput {
    readonly memory: {
        readonly buffer: ArrayBuffer
        grow(pages: number): number
    }
    readonly rpdf_abi_version: () => number
    readonly rpdf_ir_version: () => number
    readonly rpdf_default_max_font_bytes: () => number
    readonly rpdf_request: (length: number) => number
    readonly rpdf_call: (operation: number, engine: number) => number
    readonly rpdf_result_ptr: (part: number) => number
    readonly rpdf_result_len: (part: number) => number
    readonly rpdf_release: () => void
    readonly rpdf_engine_drop: (handle: number) => void
    /** Only in the engine for browsers, which has no dictionaries. */
    readonly rpdf_take_missing_dictionaries?: () => number
}

export type WasmBytes = ArrayBuffer | ArrayBufferView

export type InitInput = string | URL | Request | Response | WasmBytes | object

/** Collects detailed rendering values and theme warnings in TypeScript. */
export interface WasmRenderReport {
    pages(count: number): void
    warning(
        code: string,
        message: string,
        path: string | undefined,
        className: string | undefined,
        suggestion: string | undefined,
    ): void
    diagnostic(
        pageIndex: number,
        path: string,
        reason: string,
        message: string,
    ): void
    image?(value: BackendImageDiagnostic): void
}

/** The glue without its value conversions, which take it as an argument. */
export type RawWasmBinding = Omit<
    typeof import('../abi.ts'),
    'createWasmValues'
>

/**
 * The glue as it loads: from the package, or from files copied out of
 * another version. Those from before 1.2.0 have no value conversions, and
 * the backend refuses them.
 */
export type WasmBinding = RawWasmBinding & {
    readonly createWasmValues?: typeof import('../values.ts').createWasmValues
}

/** A compiled `WebAssembly.Module`. */
export type WasmCompiledModule = object

/**
 * The compiled `rentnerpdf_wasm_bg.wasm`: its bytes, its URL or a compiled
 * `WebAssembly.Module` (Cloudflare Workers import `.wasm` files as one).
 * The module is typed as `object` so the package needs no DOM types.
 */
export type WasmModuleSource =
    Uint8Array | ArrayBuffer | URL | string | WasmCompiledModule

/** A font in registration order, identified as a user or default font. */
export type RegisteredFont = readonly [bytes: Uint8Array, isDefault: boolean]

/** What the backend uses of an engine, with the glue of 1.2.0 or later. */
export interface WasmEngine {
    readonly maxInputBytes: number
    readonly maxAssetBytes: number
    readonly maxFontBytes: number
    // `progress` receives the render's progress; the glue of older builds
    // ignores it.
    render(
        input: Uint8Array,
        assets: Uint8Array[],
        progress?: BackendProgress,
    ): Uint8Array
    renderDetailed(
        input: Uint8Array,
        assets: Uint8Array[],
        progress?: BackendProgress,
    ): BackendRenderResult
    renderMarkup(
        markup: Uint8Array,
        assets: Uint8Array[],
        channel?: DataChannel,
        progress?: BackendProgress,
    ): Uint8Array
    renderMarkupDetailed(
        markup: Uint8Array,
        assets: Uint8Array[],
        channel?: DataChannel,
        progress?: BackendProgress,
    ): BackendRenderResult
    /**
     * Absent in the glue of older builds, which render the PDF instead.
     * Builds before 1.4 return the preview without a report.
     */
    renderPreview?(
        input: Uint8Array,
        assets: Uint8Array[],
        request: string,
        progress?: BackendProgress,
    ): BackendRenderResult | Uint8Array
    renderMarkupPreview?(
        markup: Uint8Array,
        assets: Uint8Array[],
        channel: DataChannel | undefined,
        request: string,
        progress?: BackendProgress,
    ): BackendRenderResult | Uint8Array
    exportPages(source: Uint8Array, pages: readonly number[]): Uint8Array
    mergePdfs(
        sources: readonly Uint8Array[],
        parts: readonly number[],
    ): Uint8Array
    /** Absent in the glue of builds before 1.5. */
    encryptPdf?(
        source: Uint8Array,
        encryption: BackendEncryption,
        seed: Uint8Array,
    ): Uint8Array
    getInvoiceFile(source: Uint8Array): BackendInvoiceFile | undefined
    stats(): EngineStats
    themeWarnings(): readonly BackendWarning[]
    registerFont(font: Uint8Array): void
    free(): void
}

/** The value conversions provided by the WebAssembly glue. */
export interface WasmValues {
    instantiateEngine(
        options: EngineOptions,
        fonts: readonly RegisteredFont[],
    ): WasmEngine
    prepareDebugMarkup(
        markup: Uint8Array,
        maxInputBytes: number,
    ): Uint8Array | undefined
    markupDebugPaths(markup: Uint8Array): readonly BackendDebugPath[]
    decodeWasmError(error: unknown): unknown
}
