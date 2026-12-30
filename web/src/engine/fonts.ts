// The bytes of font files as engines take them, from the same sources as
// images. `EngineOptions.fonts` also takes places (`font-files.ts`).
import { brokenDataUrl, dataUrlBytes, isDataUrl } from './data-url.ts'
import type { FontSource } from './Types/engine.types.ts'

/**
 * The bytes of a font file; `name` says in errors where it came from, for
 * example `fonts[2]`, and `others` what is allowed besides the bytes.
 */
export function fontBytes(
    font: FontSource,
    name: string,
    others = '',
): Uint8Array {
    if (font instanceof Uint8Array) return font
    if (font instanceof ArrayBuffer) return new Uint8Array(font)
    if (typeof font === 'string' && isDataUrl(font)) {
        const bytes = dataUrlBytes(font)
        if (bytes === undefined)
            throw new TypeError(brokenDataUrl(name, 'data:font/woff2;base64,…'))
        return bytes
    }
    throw new TypeError(
        `${name} must be ${others}the bytes of a TrueType, OpenType, WOFF2 or WOFF font (Uint8Array, ArrayBuffer or a data URL)${others === '' ? '; read the file first' : ''}`,
    )
}
