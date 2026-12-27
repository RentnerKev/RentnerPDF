// The WOFF2 form of `glyf`, `loca` and `hmtx`.
import { concat, type FontTables, table, view } from './sfnt.ts'

/** Flags of a point in `glyf`. */
const ON_CURVE = 0x01
const X_SHORT = 0x02
const Y_SHORT = 0x04
const REPEAT = 0x08
const X_SAME = 0x10
const Y_SAME = 0x20
const OVERLAPS = 0x40
const CUBIC = 0x80

/** Flags of a component of a composite glyph. */
const WORD_ARGUMENTS = 0x0001
const SCALE = 0x0008
const MORE_COMPONENTS = 0x0020
const TWO_SCALES = 0x0040
const TWO_BY_TWO = 0x0080
const INSTRUCTIONS = 0x0100

interface Streams {
    readonly contours: number[]
    readonly points: number[]
    readonly flags: number[]
    readonly glyphs: number[]
    readonly composites: number[]
    readonly boxes: number[]
    readonly instructions: number[]
}

function short(value: number): number[] {
    return [(value >> 8) & 0xff, value & 0xff]
}

/** `255UInt16`. */
function packedShort(value: number): number[] {
    if (value < 253) return [value]
    if (value < 506) return [255, value - 253]
    if (value < 762) return [254, value - 506]
    return [253, ...short(value)]
}

/** Appends the distance between two points in the shortest form. */
function writePoint(
    streams: Streams,
    onCurve: boolean,
    dx: number,
    dy: number,
): void {
    const [x, y] = [Math.abs(dx), Math.abs(dy)]
    const curve = onCurve ? 0 : 0x80
    const signs = (dx < 0 ? 0 : 1) + (dy < 0 ? 0 : 2)
    function add(flag: number, ...bytes: number[]): void {
        streams.flags.push(curve + flag)
        streams.glyphs.push(...bytes)
    }
    if (dx === 0 && y < 1280) add(((y & 0xf00) >> 7) + (signs >> 1), y & 0xff)
    else if (dy === 0 && x < 1280)
        add(10 + ((x & 0xf00) >> 7) + (signs & 1), x & 0xff)
    else if (x < 65 && y < 65 && x > 0 && y > 0)
        add(
            20 + ((x - 1) & 0x30) + (((y - 1) & 0x30) >> 2) + signs,
            (((x - 1) & 0x0f) << 4) | ((y - 1) & 0x0f),
        )
    else if (x < 769 && y < 769 && x > 0 && y > 0)
        add(
            84 + 12 * ((x - 1) >> 8) + 4 * ((y - 1) >> 8) + signs,
            (x - 1) & 0xff,
            (y - 1) & 0xff,
        )
    else if (x < 4096 && y < 4096)
        add(120 + signs, x >> 4, ((x & 0x0f) << 4) | (y >> 8), y & 0xff)
    else add(124 + signs, ...short(x), ...short(y))
}

/** The points of a simple glyph; `undefined` if it has cubic curves. */
function readPoints(glyph: DataView, start: number, count: number) {
    const flags: number[] = []
    let offset = start
    while (flags.length < count) {
        const flag = glyph.getUint8(offset)
        offset += 1
        const repeats = flag & REPEAT ? glyph.getUint8(offset) : 0
        if (flag & REPEAT) offset += 1
        for (let index = 0; index <= repeats; index += 1) flags.push(flag)
    }
    if (flags.some((flag) => flag & CUBIC)) return undefined
    function distances(shortFlag: number, sameFlag: number): number[] {
        return flags.map((flag) => {
            if (flag & shortFlag) {
                const size = glyph.getUint8(offset)
                offset += 1
                return flag & sameFlag ? size : -size
            }
            if (flag & sameFlag) return 0
            offset += 2
            return glyph.getInt16(offset - 2)
        })
    }
    const xs = distances(X_SHORT, X_SAME)
    const ys = distances(Y_SHORT, Y_SAME)
    return { flags, xs, ys }
}

/** The smallest and the largest of coordinates given by their distances. */
function range(distances: readonly number[]): [number, number] {
    let position = 0
    const positions = distances.map((distance) => (position += distance))
    return [Math.min(...positions), Math.max(...positions)]
}

/** The bounding box of points that are given by their distances. */
function bounds(xs: readonly number[], ys: readonly number[]): number[] {
    const [left, right] = range(xs)
    const [bottom, top] = range(ys)
    return [left, bottom, right, top]
}

function writeInstructions(
    streams: Streams,
    glyph: DataView,
    offset: number,
): number {
    const length = glyph.getUint16(offset)
    streams.glyphs.push(...packedShort(length))
    for (let index = 0; index < length; index += 1)
        streams.instructions.push(glyph.getUint8(offset + 2 + index))
    return offset + 2 + length
}

function writeComposite(streams: Streams, glyph: DataView): void {
    let offset = 10
    let flags = MORE_COMPONENTS
    let instructions = false
    while (flags & MORE_COMPONENTS) {
        flags = glyph.getUint16(offset)
        instructions ||= (flags & INSTRUCTIONS) !== 0
        let length = flags & WORD_ARGUMENTS ? 8 : 6
        if (flags & SCALE) length += 2
        else if (flags & TWO_SCALES) length += 4
        else if (flags & TWO_BY_TWO) length += 8
        for (let index = 0; index < length; index += 1)
            streams.composites.push(glyph.getUint8(offset + index))
        offset += length
    }
    if (instructions) writeInstructions(streams, glyph, offset)
}

/**
 * The size of `glyf` that font tools write into WOFF2 files: they first move
 * every glyph to a multiple of four bytes.
 */
export function alignedGlyphsSize(tables: FontTables): number {
    const loca = view(table(tables, 'loca'))
    const count = view(table(tables, 'maxp')).getUint16(4)
    const long = view(table(tables, 'head')).getInt16(50) !== 0
    function offsetOf(glyph: number): number {
        return long ? loca.getUint32(glyph * 4) : loca.getUint16(glyph * 2) * 2
    }
    let size = 0
    for (let glyph = 0; glyph < count; glyph += 1)
        size += Math.ceil((offsetOf(glyph + 1) - offsetOf(glyph)) / 4) * 4
    return size
}

/**
 * The WOFF2 form of `glyf`; `undefined` for glyphs with cubic curves, which
 * the form cannot store.
 */
export function packGlyphs(tables: FontTables): Uint8Array | undefined {
    const glyf = table(tables, 'glyf')
    const loca = view(table(tables, 'loca'))
    const format = view(table(tables, 'head')).getInt16(50)
    const count = view(table(tables, 'maxp')).getUint16(4)
    const streams: Streams = {
        contours: [],
        points: [],
        flags: [],
        glyphs: [],
        composites: [],
        boxes: [],
        instructions: [],
    }
    const boxBits = new Uint8Array(Math.ceil(count / 32) * 4)
    const overlapBits = new Uint8Array(Math.ceil(count / 8))
    function offsetOf(glyph: number): number {
        return format === 0
            ? loca.getUint16(glyph * 2) * 2
            : loca.getUint32(glyph * 4)
    }
    for (let index = 0; index < count; index += 1) {
        const bytes = glyf.subarray(offsetOf(index), offsetOf(index + 1))
        const bit = 0x80 >> (index % 8)
        const byte = Math.floor(index / 8)
        if (bytes.length === 0) {
            streams.contours.push(0, 0)
            continue
        }
        const glyph = view(bytes)
        const contours = glyph.getInt16(0)
        streams.contours.push(...short(contours))
        let computed: number[] | undefined
        if (contours < 0) writeComposite(streams, glyph)
        else {
            let previous = -1
            for (let contour = 0; contour < contours; contour += 1) {
                const end = glyph.getUint16(10 + contour * 2)
                streams.points.push(...packedShort(end - previous))
                previous = end
            }
            const instructions = 10 + contours * 2
            const start = instructions + 2 + glyph.getUint16(instructions)
            const points = readPoints(glyph, start, previous + 1)
            if (points === undefined) return undefined
            const { flags, xs, ys } = points
            if ((flags[0] ?? 0) & OVERLAPS)
                overlapBits[byte] = (overlapBits[byte] ?? 0) | bit
            for (const [point, flag] of flags.entries())
                writePoint(
                    streams,
                    (flag & ON_CURVE) !== 0,
                    xs[point] ?? 0,
                    ys[point] ?? 0,
                )
            writeInstructions(streams, glyph, instructions)
            computed = bounds(xs, ys)
        }
        const box = [2, 4, 6, 8].map((offset) => glyph.getInt16(offset))
        if (box.some((edge, side) => edge !== computed?.[side])) {
            boxBits[byte] = (boxBits[byte] ?? 0) | bit
            streams.boxes.push(...box.flatMap(short))
        }
    }
    const overlaps = overlapBits.some((byte) => byte !== 0)
    const header = new DataView(new ArrayBuffer(36))
    header.setUint16(2, overlaps ? 1 : 0)
    header.setUint16(4, count)
    header.setUint16(6, format)
    const parts = [
        streams.contours,
        streams.points,
        streams.flags,
        streams.glyphs,
        streams.composites,
        concat([boxBits, streams.boxes]),
        streams.instructions,
    ]
    for (const [index, part] of parts.entries())
        header.setUint32(8 + index * 4, part.length)
    return concat([
        new Uint8Array(header.buffer),
        ...parts,
        overlaps ? overlapBits : [],
    ])
}

/**
 * The WOFF2 form of `hmtx`, without the side bearings that equal the left
 * edges of the glyphs; `undefined` if there are none to leave out.
 */
export function packMetrics(tables: FontTables): Uint8Array | undefined {
    const hmtx = view(table(tables, 'hmtx'))
    const widths = view(table(tables, 'hhea')).getUint16(34)
    const count = view(table(tables, 'maxp')).getUint16(4)
    const glyf = view(table(tables, 'glyf'))
    const loca = view(table(tables, 'loca'))
    const long = view(table(tables, 'head')).getInt16(50) !== 0
    function offsetOf(glyph: number): number {
        return long ? loca.getUint32(glyph * 4) : loca.getUint16(glyph * 2) * 2
    }
    const advances: number[] = []
    const bearings: number[] = []
    const later: number[] = []
    let [same, sameLater] = [true, true]
    for (let glyph = 0; glyph < count; glyph += 1) {
        const start = offsetOf(glyph)
        const edge =
            start === offsetOf(glyph + 1) ? 0 : glyf.getInt16(start + 2)
        if (glyph < widths) {
            const bearing = hmtx.getInt16(glyph * 4 + 2)
            advances.push(...short(hmtx.getUint16(glyph * 4)))
            bearings.push(...short(bearing))
            same &&= bearing === edge
        } else {
            const bearing = hmtx.getInt16(widths * 2 + glyph * 2)
            later.push(...short(bearing))
            sameLater &&= bearing === edge
        }
    }
    if (!same && !sameLater) return undefined
    return concat([
        [(same ? 1 : 0) | (sameLater ? 2 : 0)],
        advances,
        same ? [] : bearings,
        sameLater ? [] : later,
    ])
}
