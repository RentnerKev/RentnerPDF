// Writes WOFF2 files for tests, with the forms of the glyphs and their
// metrics that font tools use.
import { brotliCompressSync } from 'node:zlib'
import {
    concat,
    flavor,
    type FontTables,
    readTables,
    table,
    tagBytes,
    view,
} from './sfnt.ts'
import { alignedGlyphsSize, packGlyphs, packMetrics } from './woff2-glyphs.ts'

/** The tags that the table directory stores as an index. */
const KNOWN_TAGS =
    'cmap head hhea hmtx maxp name OS/2 post cvt_ fpgm glyf loca prep CFF_ VORG EBDT EBLC gasp hdmx kern LTSH PCLT VDMX vhea vmtx BASE GDEF GPOS GSUB EBSC JSTF MATH CBDT CBLC COLR CPAL SVG_ sbix acnt avar bdat bloc bsln cvar fdsc feat fmtx fvar gvar hsty just lcar mort morx opbd prop trak Zapf Silf Glat Gloc Feat Sill'
        .split(' ')
        .map((tag) => tag.replace('_', ' '))

export interface Woff2Options {
    /** Whether glyphs and metrics get their WOFF2 form; the default is true. */
    readonly transform?: boolean
    /** Leaves the stream unpacked, so that single bytes of tables can change. */
    readonly stored?: boolean
}

/** `UIntBase128`. */
function base128(value: number): number[] {
    const bytes = [value & 0x7f]
    for (let rest = value >>> 7; rest > 0; rest >>>= 7)
        bytes.unshift((rest & 0x7f) | 0x80)
    return bytes
}

/** A Brotli stream that has its data as it is, in blocks of 64 KiB. */
function storedStream(bytes: Uint8Array): Uint8Array {
    const SIZE = 0x1_0000
    // The size of the window takes one bit. An empty block after it fills the
    // byte, so that the other blocks start at a byte.
    const parts: ArrayLike<number>[] = [[0x0c]]
    for (let start = 0; start < bytes.length; start += SIZE) {
        const block = bytes.subarray(start, start + SIZE)
        // Not the last block, four digits for the length, not packed.
        const header = ((block.length - 1) << 3) | (1 << 19)
        parts.push([header & 0xff, (header >> 8) & 0xff, header >> 16], block)
    }
    // The last block, empty.
    parts.push([0x03])
    return concat(parts)
}

/** The tables as WOFF2 stores them, in the order of the directory. */
function storedTables(tables: FontTables, transform: boolean) {
    const packed = transform && tables.has('glyf')
    const glyphs = packed ? packGlyphs(tables) : undefined
    const metrics =
        packed && tables.has('hmtx') && tables.has('hhea')
            ? packMetrics(tables)
            : undefined
    // `loca` follows `glyf` in the order of the tags too.
    return [...tables]
        .filter(([tag]) => tag !== 'DSIG')
        .toSorted(([a], [b]) => (a < b ? -1 : 1))
        .map(([tag, bytes]) => {
            const size = bytes.length
            if (tag === 'glyf')
                return glyphs === undefined
                    ? { tag, size, bytes, version: 3 }
                    : {
                          tag,
                          size: alignedGlyphsSize(tables),
                          bytes: glyphs,
                          version: 0,
                          packed: true,
                      }
            if (tag === 'loca')
                return glyphs === undefined
                    ? { tag, size, bytes, version: 3 }
                    : {
                          tag,
                          size,
                          bytes: new Uint8Array(),
                          version: 0,
                          packed: true,
                      }
            if (tag === 'hmtx' && metrics !== undefined)
                return { tag, size, bytes: metrics, version: 1, packed: true }
            return { tag, size, bytes, version: 0 }
        })
}

/** The font as a WOFF2 file. */
export function woff2(
    font: Uint8Array,
    { transform = true, stored = false }: Woff2Options = {},
): Uint8Array {
    const tables = new Map(readTables(font))
    // The flag says that the font was packed without loss, as the format asks.
    const head = Uint8Array.from(table(tables, 'head'))
    head[16] = (head[16] ?? 0) | 0x08
    tables.set('head', head)

    const entries = storedTables(tables, transform)
    const directory = entries.flatMap(
        ({ tag, size, bytes, version, packed }) => {
            const known = KNOWN_TAGS.indexOf(tag)
            return [
                (known === -1 ? 63 : known) | (version << 6),
                ...(known === -1 ? tagBytes(tag) : []),
                ...base128(size),
                ...(packed === true ? base128(bytes.length) : []),
            ]
        },
    )
    const content = concat(entries.map(({ bytes }) => bytes))
    const stream = stored ? storedStream(content) : brotliCompressSync(content)
    const header = new Uint8Array(48)
    const fields = view(header)
    header.set(tagBytes('wOF2'))
    fields.setUint32(4, flavor(tables))
    const length = header.length + directory.length + stream.length
    // Browsers want files whose length is a multiple of four.
    const padding = -length & 3
    fields.setUint32(8, length + padding)
    fields.setUint16(12, entries.length)
    fields.setUint32(16, font.length)
    fields.setUint32(20, stream.length)
    return concat([header, directory, stream, new Uint8Array(padding)])
}
