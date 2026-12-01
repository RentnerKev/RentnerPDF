import type { DataChannel } from '../../ir/ir.generated.ts'
import type { BackendTheme } from '../../theme/Types/theme.ts'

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
    readonly class?: string
    readonly suggestion?: string
}

/** A wrap diagnostic as both bindings return it. */
export interface BackendWrapDiagnostic {
    readonly page: number
    readonly path: string
    readonly reason: string
    readonly message: string
}

/** A `renderDetailed` result as both bindings return it. */
export interface BackendRenderResult {
    readonly pdf: Uint8Array
    readonly pageCount: number
    readonly warnings: readonly BackendWarning[]
    readonly diagnostics: readonly BackendWrapDiagnostic[]
}

/** An engine of one backend with its fonts registered. */
export interface Backend {
    readonly name: BackendName
    /** `INVALID_THEME` warnings for the parts of the theme the engine could not read. */
    readonly themeWarnings: readonly BackendWarning[]
    render(document: EncodedDocument): Promise<Uint8Array>
    renderDetailed(document: EncodedDocument): Promise<BackendRenderResult>
    renderSync(document: EncodedDocument): Uint8Array
    renderMarkup(document: EncodedMarkup): Promise<Uint8Array>
    renderMarkupDetailed(document: EncodedMarkup): Promise<BackendRenderResult>
    /** The IR paths of the markup's elements that carry a `debug` id. */
    markupDebugPaths(markup: Uint8Array): readonly BackendDebugPath[]
}

/** What every backend needs to create its engine. */
export interface BackendOptions {
    readonly fonts: readonly Uint8Array[]
    readonly defaultFonts: readonly Uint8Array[]
    readonly strict: boolean
    /** `EngineOptions.cache.imageBytesMax`; `undefined` keeps the default. */
    readonly imageCacheBytes: number | undefined
    /** `EngineOptions.theme` and `rootFontSize`; `undefined` keeps the built-in theme. */
    readonly theme?: BackendTheme | undefined
}
