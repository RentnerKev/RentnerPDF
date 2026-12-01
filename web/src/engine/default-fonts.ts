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

const directory = new URL('../fonts/', import.meta.url)
let loading: Promise<Uint8Array[]> | undefined

// Files are read from disk in Node.js and Bun; elsewhere they are fetched
// next to the compiled code. Both backends register them as bytes.
const readFont = async (name: string): Promise<Uint8Array> => {
    const url = new URL(name, directory)
    if (url.protocol === 'file:') {
        const { readFile } = await import('node:fs/promises')
        return new Uint8Array(await readFile(url))
    }
    const response = await fetch(url)
    if (!response.ok) throw new Error(`HTTP ${response.status} for ${url.href}`)
    return new Uint8Array(await response.arrayBuffer())
}

/** Reads the bundled fonts once per process; a failed read is retried later. */
export function loadDefaultFonts(): Promise<Uint8Array[]> {
    loading ??= Promise.all(defaultFontFiles.map(readFont)).catch(
        (error: unknown) => {
            loading = undefined
            throw new Error(
                'Cannot read the default fonts bundled with @rentnerkev/pdf. Reinstall the package, or pass createEngine({ defaultFont: false }) with your own fonts.',
                { cause: error },
            )
        },
    )
    return loading
}
