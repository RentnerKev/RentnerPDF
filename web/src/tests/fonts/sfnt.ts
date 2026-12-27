// Font files for tests: their tables, and new files from changed tables.

/** The tables of a font by tag. */
export type FontTables = ReadonlyMap<string, Uint8Array>

export function view(bytes: Uint8Array): DataView {
    return new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength)
}

/** The bytes of a table that the font must have. */
export function table(tables: FontTables, tag: string): Uint8Array {
    const bytes = tables.get(tag)
    if (bytes === undefined) throw new Error(`the font has no ${tag} table`)
    return bytes
}

export function readTables(font: Uint8Array): FontTables {
    const data = view(font)
    const tables = new Map<string, Uint8Array>()
    for (let index = 0; index < data.getUint16(4); index += 1) {
        const record = 12 + index * 16
        const start = data.getUint32(record + 8)
        tables.set(
            String.fromCharCode(...font.subarray(record, record + 4)),
            font.subarray(start, start + data.getUint32(record + 12)),
        )
    }
    return tables
}

/** The first four bytes of a font file with these tables. */
export function flavor(tables: FontTables): number {
    return tables.has('CFF ') || tables.has('CFF2') ? 0x4f_54_54_4f : 0x1_0000
}

export function tagBytes(tag: string): number[] {
    return Array.from(tag, (character) => character.charCodeAt(0))
}

export function concat(parts: readonly ArrayLike<number>[]): Uint8Array {
    const bytes = new Uint8Array(
        parts.reduce((length, part) => length + part.length, 0),
    )
    let offset = 0
    for (const part of parts) {
        bytes.set(part, offset)
        offset += part.length
    }
    return bytes
}

/** A plain font file; readers of the engine do not need the checksums. */
export function writeFont(tables: FontTables): Uint8Array {
    const header = new DataView(new ArrayBuffer(12 + tables.size * 16))
    header.setUint32(0, flavor(tables))
    header.setUint16(4, tables.size)
    const parts: ArrayLike<number>[] = [new Uint8Array(header.buffer)]
    let offset = header.byteLength
    const sorted = [...tables].toSorted(([a], [b]) => (a < b ? -1 : 1))
    for (const [index, [tag, bytes]] of sorted.entries()) {
        const record = 12 + index * 16
        for (const [position, byte] of tagBytes(tag).entries())
            header.setUint8(record + position, byte)
        header.setUint32(record + 8, offset)
        header.setUint32(record + 12, bytes.length)
        const padding = -bytes.length & 3
        parts.push(bytes, new Uint8Array(padding))
        offset += bytes.length + padding
    }
    return concat(parts)
}
