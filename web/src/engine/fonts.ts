// Font files as engines take them: `EngineOptions.fonts` and
// `registerFont()` accept the same bytes as image sources.
import type { FontSource } from './Types/engine.types.ts'

/**
 * The bytes of a font file; `name` says in errors where it came from, for
 * example `fonts[2]`.
 */
export function fontBytes(font: FontSource, name: string): Uint8Array {
    if (font instanceof Uint8Array) return font
    if (font instanceof ArrayBuffer) return new Uint8Array(font)
    throw new TypeError(
        `${name} must be the bytes of a TrueType or OpenType font (Uint8Array or ArrayBuffer); read the file first`,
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
