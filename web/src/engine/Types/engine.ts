import type { DocumentInput } from '../../ir/Types/input.ts'
import type { PdfElement } from '../../jsx/Types/element.ts'
import type { WasmModuleSource } from '../../wasm/loader.ts'
import type { BackendChoice, BackendName } from './backend.ts'
import type { RenderResult } from './render-result.ts'

/**
 * What the engine renders: a JSX element (evaluated to the IR first; its root
 * must render a `Document`) or an IR document, for example from the
 * factories.
 */
export type RenderInput = PdfElement | DocumentInput

export interface EngineOptions {
    /**
     * TrueType or OpenType font files. The first font's family is the default
     * family; every font also serves as fallback for characters the others
     * lack. A family defined here replaces the bundled font of the same name.
     */
    fonts?: readonly Uint8Array[]
    /**
     * Registers the bundled Noto Sans family (Regular, Bold, Italic, Bold
     * Italic; Latin, Greek, Cyrillic). It is the default family when `fonts`
     * is empty. Defaults to `true`.
     */
    defaultFont?: boolean
    /**
     * Turns the warnings `UNKNOWN_CLASS`, `INVALID_VALUE` and
     * `UNSUPPORTED_CLASS` into `UNSUPPORTED_CLASS` errors. `IGNORED_VARIANT`
     * and `NO_EFFECT` stay warnings, so components shared with a web UI also
     * render in strict mode.
     */
    strict?: boolean
    /** Sizes of the engine's caches, which repeated renders share. */
    cache?: CacheOptions
    /**
     * The engine implementation. `auto` (the default) uses the native addon
     * when it loads for this platform and falls back to the WebAssembly
     * engine from `@rentnerkev/pdf-wasm`; `native` and `wasm` use only that
     * backend. Both render the same documents to the same bytes.
     */
    backend?: BackendChoice
    /**
     * WebAssembly backend: the compiled module (`rentnerpdf_wasm_bg.wasm`)
     * as bytes, a `WebAssembly.Module` or a URL, for runtimes that cannot
     * read it next to the package's JavaScript (Cloudflare Workers import it
     * as a module). Only the first WebAssembly engine of a process loads it.
     */
    wasmModule?: WasmModuleSource
}

export interface CacheOptions {
    /**
     * Approximate memory in bytes for decoded images, SVGs and letterhead
     * PDFs, found by their content: the same logo in every invoice is read
     * once. The least recently used assets go first; `0` disables the
     * cache. An integer up to 4 GiB; defaults to 64 MiB.
     */
    imageBytesMax?: number
}

export interface Engine {
    /** The backend this engine renders with. */
    readonly backend: BackendName
    /**
     * Evaluates the components, then renders: off the event loop on the
     * native backend (libuv thread pool); on the calling thread on the
     * WebAssembly backend. Components may be `async`.
     */
    render(input: RenderInput): Promise<Uint8Array>
    /** Renders like `render` and also returns the page count and warnings. */
    renderDetailed(input: RenderInput): Promise<RenderResult>
    /**
     * Renders on the calling thread; for scripts and CLIs. Components must be
     * synchronous: an `async` component fails with `INVALID_DOCUMENT`.
     */
    renderSync(input: RenderInput): Uint8Array
}
