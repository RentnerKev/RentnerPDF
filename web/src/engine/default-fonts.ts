import { readFileUrl } from './asset-base.ts'
import { defaultFontUrls } from './default-font-urls.ts'

/** The reads in progress or done, by asset base URL (`undefined`: the package). */
const loading = new Map<string | undefined, Promise<Uint8Array[]>>()

async function fetchFont(url: URL, signal?: AbortSignal): Promise<Uint8Array> {
    const response = await fetch(url, signal && { signal })
    if (!response.ok) throw new Error(`HTTP ${response.status} for ${url.href}`)
    return new Uint8Array(await response.arrayBuffer())
}

export function readFontFile(
    url: URL,
    signal?: AbortSignal,
): Promise<Uint8Array> {
    return url.protocol === 'file:'
        ? readFileUrl(url, 'fonts')
        : fetchFont(url, signal)
}

export function readFontFiles(files: readonly URL[]): Promise<Uint8Array[]> {
    return Promise.all(files.map((file) => readFontFile(file)))
}

/** Where the fonts were expected, for the error message. */
function fontSource(assetBaseUrl: string | undefined): string {
    return assetBaseUrl === undefined
        ? 'bundled with @rentnerkev/pdf. Reinstall the package'
        : `from ${new URL('fonts/', assetBaseUrl).href}. Copy dist/fonts of @rentnerkev/pdf there`
}

/**
 * Reads the default fonts once per process and asset base URL (from
 * `EngineOptions.assetBaseUrl`, already resolved); a failed read is
 * retried later.
 */
export function loadDefaultFonts(assetBaseUrl?: string): Promise<Uint8Array[]> {
    const cached = loading.get(assetBaseUrl)
    if (cached !== undefined) return cached
    const reading = readFontFiles(defaultFontUrls(assetBaseUrl)).catch(
        (error: unknown) => {
            loading.delete(assetBaseUrl)
            throw new Error(
                `Cannot read the default fonts ${fontSource(assetBaseUrl)}, or pass createEngine({ defaultFont: false }) with your own fonts.`,
                { cause: error },
            )
        },
    )
    loading.set(assetBaseUrl, reading)
    return reading
}
