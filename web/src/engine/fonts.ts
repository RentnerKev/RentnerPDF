// Font files as engines take them: `EngineOptions.fonts` and
// `registerFont()` accept the same sources as images.
import { brokenDataUrl, dataUrlBytes, isDataUrl } from './data-url.ts'
import type { FontSource } from './Types/engine.types.ts'

/**
 * The bytes of a font file; `name` says in errors where it came from, for
 * example `fonts[2]`.
 */
export function fontBytes(font: FontSource, name: string): Uint8Array {
    if (font instanceof Uint8Array) return font
    if (font instanceof ArrayBuffer) return new Uint8Array(font)
    if (typeof font === 'string' && isDataUrl(font)) {
        const bytes = dataUrlBytes(font)
        if (bytes === undefined)
            throw new TypeError(brokenDataUrl(name, 'data:font/woff2;base64,…'))
        return bytes
    }
    throw new TypeError(
        `${name} must be the bytes of a TrueType, OpenType, WOFF2 or WOFF font (Uint8Array or ArrayBuffer) or a data URL with them; read the file first`,
    )
}

/** `EngineOptions.fonts` as bytes. */
export function fontList(
    fonts: readonly FontSource[] | undefined,
): Uint8Array[] {
    return (fonts ?? []).map((font, index) =>
        fontBytes(font, `fonts[${index}]`),
    )
}
