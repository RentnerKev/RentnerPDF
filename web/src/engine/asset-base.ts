// `EngineOptions.assetBaseUrl`: where a realm loads the WebAssembly engine
// and the default fonts from when a bundler has moved the package's code
// away from its files. Without it, the loaders use the files next to
// their own modules.

/** The page's or the worker's location, typed without the DOM library. */
export function currentLocation(): string | undefined {
    return (globalThis as { readonly location?: { readonly href?: string } })
        .location?.href
}

/** The files of Node.js, Bun and Deno; browsers have none. */
export function fileSystem() {
    return globalThis.process?.getBuiltinModule?.('fs')
}

let hasProject = true

/**
 * For Cloudflare Workers: with `nodejs_compat` they have `node:fs`, but none
 * of the files of the project.
 */
export function useNoProjectFiles(): void {
    hasProject = false
}

/** {@link fileSystem} where it has the files of the project: fonts, pictures. */
export function projectFiles() {
    return hasProject ? fileSystem() : undefined
}

/** Whether this is a browser: a page or one of its workers. */
export function isPage(): boolean {
    return currentLocation() !== undefined && fileSystem() === undefined
}

/**
 * Resolves `assetBaseUrl` to an absolute directory URL that ends with a
 * slash; a relative URL resolves against `location` (the page, or the
 * worker's script).
 */
export function resolveAssetBaseUrl(
    base: string | URL | undefined,
): string | undefined {
    if (base === undefined) return undefined
    let url: URL
    try {
        url = new URL(base, currentLocation())
    } catch (error) {
        throw new TypeError(
            `assetBaseUrl must be an absolute URL or relative to the page; got ${String(base)}`,
            { cause: error },
        )
    }
    if (!url.pathname.endsWith('/')) url.pathname = `${url.pathname}/`
    return url.href
}

/**
 * A URL string resolved against `location`, as fetch resolves it in this
 * realm; unchanged without a location or when it is no URL.
 */
export function resolveLocationUrl(url: string): string {
    const base = currentLocation()
    if (base === undefined) return url
    try {
        return new URL(url, base).href
    } catch {
        return url
    }
}

/**
 * The file at `path` under a resolved `assetBaseUrl`, with the base's
 * query (the token of a signed URL, say), which a relative URL drops.
 */
export function assetUrl(path: string, base: string): URL {
    const url = new URL(path, base)
    url.search = new URL(base).search
    return url
}

/**
 * Reads a `file:` URL from disk, which fetch cannot load. Only Node.js and Bun
 * can; `what` names the file in the error, for example `fonts`.
 */
export async function readFileUrl(url: URL, what: string): Promise<Uint8Array> {
    const files = fileSystem()
    if (files === undefined) {
        throw new Error(
            `Loading ${what} from file URLs requires Node.js or Bun`,
        )
    }
    const bytes = await files.promises.readFile(url)
    return new Uint8Array(bytes.buffer, bytes.byteOffset, bytes.byteLength)
}
