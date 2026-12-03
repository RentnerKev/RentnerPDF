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

let loading: Promise<Uint8Array[]> | undefined

const fetchFont = async (url: URL): Promise<Uint8Array> => {
    const response = await fetch(url)
    if (!response.ok) throw new Error(`HTTP ${response.status} for ${url.href}`)
    return new Uint8Array(await response.arrayBuffer())
}

const readBundledFonts = async (): Promise<Uint8Array[]> => {
    // Keep literal URLs so file tracers include the fonts with the package.
    const urls = {
        'NotoSans-Regular.ttf': new URL(
            '../fonts/NotoSans-Regular.ttf',
            import.meta.url,
        ),
        'NotoSans-Bold.ttf': new URL(
            '../fonts/NotoSans-Bold.ttf',
            import.meta.url,
        ),
        'NotoSans-Italic.ttf': new URL(
            '../fonts/NotoSans-Italic.ttf',
            import.meta.url,
        ),
        'NotoSans-BoldItalic.ttf': new URL(
            '../fonts/NotoSans-BoldItalic.ttf',
            import.meta.url,
        ),
    }
    const files = defaultFontFiles.map((name) => urls[name])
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

/** Reads the bundled fonts once per process; a failed read is retried later. */
export function loadDefaultFonts(): Promise<Uint8Array[]> {
    loading ??= readBundledFonts().catch((error: unknown) => {
        loading = undefined
        throw new Error(
            'Cannot read the default fonts bundled with @rentnerkev/pdf. Reinstall the package, or pass createEngine({ defaultFont: false }) with your own fonts.',
            { cause: error },
        )
    })
    return loading
}
