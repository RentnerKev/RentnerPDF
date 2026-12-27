// Splits the characters of a font into several files, as web fonts do.
import { readTables, table, view, writeFont } from './sfnt.ts'

/** The glyphs of a font by character, from its table for all of Unicode. */
function readCharacters(cmap: Uint8Array): Map<number, number> {
    const data = view(cmap)
    const characters = new Map<number, number>()
    for (let index = 0; index < data.getUint16(2); index += 1) {
        const start = data.getUint32(4 + index * 8 + 4)
        if (data.getUint16(start) !== 12) continue
        for (let group = 0; group < data.getUint32(start + 12); group += 1) {
            const record = start + 16 + group * 12
            const first = data.getUint32(record)
            for (let code = first; code <= data.getUint32(record + 4); code++)
                characters.set(code, data.getUint32(record + 8) + code - first)
        }
    }
    return characters
}

/** The font with only the characters that `keep` accepts; the glyphs stay. */
export function withCharacters(
    font: Uint8Array,
    keep: (code: number) => boolean,
): Uint8Array {
    const tables = new Map(readTables(font))
    const characters = [...readCharacters(table(tables, 'cmap'))].filter(
        ([code]) => keep(code),
    )
    if (characters.length === 0) throw new Error('no character is left')
    const length = 16 + characters.length * 12
    const cmap = new DataView(new ArrayBuffer(12 + length))
    // One table: Windows, all of Unicode, format 12, a group per character.
    cmap.setUint16(2, 1)
    cmap.setUint16(4, 3)
    cmap.setUint16(6, 10)
    cmap.setUint32(8, 12)
    cmap.setUint16(12, 12)
    cmap.setUint32(16, length)
    cmap.setUint32(24, characters.length)
    for (const [index, [code, glyph]] of characters.entries()) {
        const record = 28 + index * 12
        cmap.setUint32(record, code)
        cmap.setUint32(record + 4, code)
        cmap.setUint32(record + 8, glyph)
    }
    tables.set('cmap', new Uint8Array(cmap.buffer))
    return writeFont(tables)
}
