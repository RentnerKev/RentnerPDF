// The `assetBaseUrl` of the engine created last with one in this realm.
// Asynchronous outputs of invoice XML load the full validation from under
// it, where a copy of the package's `wasm/pkg/` holds its module; the
// document they evaluate does not know its engine.

let assetBase: string | undefined

/** Keeps an engine's resolved `assetBaseUrl`, if it has one. */
export function rememberAssetBase(assetBaseUrl: string | undefined): void {
    assetBase = assetBaseUrl ?? assetBase
}

/** The resolved `assetBaseUrl` of the engine created last with one. */
export function lastAssetBase(): string | undefined {
    return assetBase
}
