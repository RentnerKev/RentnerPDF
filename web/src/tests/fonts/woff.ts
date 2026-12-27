// Writes WOFF 1.0 files for tests.
import { deflateSync } from 'node:zlib'
import { concat, flavor, readTables, tagBytes, view } from './sfnt.ts'

/** The font as a WOFF file; tables that zlib does not shrink stay as they are. */
export function woff(font: Uint8Array): Uint8Array {
    const tables = readTables(font)
    const head = new Uint8Array(44 + tables.size * 20)
    const header = view(head)
    head.set(tagBytes('wOFF'))
    header.setUint32(4, flavor(tables))
    header.setUint16(12, tables.size)
    header.setUint32(16, font.length)
    const parts: ArrayLike<number>[] = [head]
    let offset = head.length
    for (const [index, [tag, bytes]] of [...tables].entries()) {
        const packed = deflateSync(bytes)
        const stored = packed.length < bytes.length ? packed : bytes
        const record = 44 + index * 20
        head.set(tagBytes(tag), record)
        header.setUint32(record + 4, offset)
        header.setUint32(record + 8, stored.length)
        header.setUint32(record + 12, bytes.length)
        const padding = -stored.length & 3
        parts.push(stored, new Uint8Array(padding))
        offset += stored.length + padding
    }
    header.setUint32(8, offset)
    return concat(parts)
}
