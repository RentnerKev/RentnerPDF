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
