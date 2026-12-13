import { assetUrl } from './asset-base.ts'

/**
 * The Noto Sans family bundled with the package (D-21), registered as default
 * fonts. The files ship next to the compiled code in `dist/fonts`, with their
 * license (`OFL.txt`) and sources (`sources.json`).
 */
export const defaultFontFiles = [
    'NotoSans-Regular.ttf',
    'NotoSans-Bold.ttf',
    'NotoSans-Italic.ttf',
    'NotoSans-BoldItalic.ttf',
] as const

/** The reads in progress or done, by asset base URL (`undefined`: the package). */
const loading = new Map<string | undefined, Promise<Uint8Array[]>>()

const fetchFont = async (url: URL): Promise<Uint8Array> => {
    const response = await fetch(url)
    if (!response.ok) throw new Error(`HTTP ${response.status} for ${url.href}`)
    return new Uint8Array(await response.arrayBuffer())
}

/**
 * The fonts next to this module. Literal URLs keep them visible to server
 * file tracers; `@vite-ignore` keeps bundlers from copying them into
 * client output (browsers use `assetBaseUrl` or a copy step instead).
 */
const bundledFontUrls = (): URL[] => {
    const urls = {
        'NotoSans-Regular.ttf': new URL(
            /* @vite-ignore */ '../fonts/NotoSans-Regular.ttf',
            import.meta.url,
        ),
        'NotoSans-Bold.ttf': new URL(
            /* @vite-ignore */ '../fonts/NotoSans-Bold.ttf',
            import.meta.url,
        ),
        'NotoSans-Italic.ttf': new URL(
            /* @vite-ignore */ '../fonts/NotoSans-Italic.ttf',
            import.meta.url,
        ),
        'NotoSans-BoldItalic.ttf': new URL(
            /* @vite-ignore */ '../fonts/NotoSans-BoldItalic.ttf',
            import.meta.url,
        ),
    }
    return defaultFontFiles.map((name) => urls[name])
}

/** The fonts in the `fonts/` directory under `assetBaseUrl`, or the package's. */
const fontUrls = (assetBaseUrl: string | undefined): URL[] =>
    assetBaseUrl === undefined
        ? bundledFontUrls()
        : defaultFontFiles.map((name) =>
              assetUrl(`fonts/${name}`, assetBaseUrl),
          )

export async function readFontFiles(
    files: readonly URL[],
): Promise<Uint8Array[]> {
    // Load the reader once and keep each file's original bytes.
    if (files[0]?.protocol === 'file:') {
        const filesystem = globalThis.process?.getBuiltinModule?.('fs')
        if (filesystem === undefined) {
            throw new Error(
                'Loading fonts from file URLs requires Node.js or Bun',
            )
        }
        return Promise.all(
            files.map(async (url) => {
                const bytes = await filesystem.promises.readFile(url)
                return new Uint8Array(
                    bytes.buffer,
                    bytes.byteOffset,
                    bytes.byteLength,
                )
            }),
        )
    }
    return Promise.all(files.map(fetchFont))
}

/** Where the fonts were expected, for the error message. */
const fontSource = (assetBaseUrl: string | undefined): string =>
    assetBaseUrl === undefined
        ? 'bundled with @rentnerkev/pdf. Reinstall the package'
        : `from ${new URL('fonts/', assetBaseUrl).href}. Copy dist/fonts of @rentnerkev/pdf there`

/**
 * Reads the default fonts once per process and asset base URL (from
 * `EngineOptions.assetBaseUrl`, already resolved); a failed read is
 * retried later.
 */
export function loadDefaultFonts(assetBaseUrl?: string): Promise<Uint8Array[]> {
    const cached = loading.get(assetBaseUrl)
    if (cached !== undefined) return cached
    const reading = readFontFiles(fontUrls(assetBaseUrl)).catch(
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
