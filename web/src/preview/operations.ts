// The drawing operations of a page or graphic.
import { decodeText, type ListReader } from './reader.ts'
import type {
    Face,
    GlyphRun,
    Op,
    OperationTables,
} from './Types/draw-list.types.ts'

/** Glyph positions are multiples of 1/256 point. */
const GLYPH_UNITS = 256

/** Canvas composite operations in the order of `pdf::BlendMode`. */
const blendModes = [
    'source-over',
    'multiply',
    'screen',
    'overlay',
    'darken',
    'lighten',
    'color-dodge',
    'color-burn',
    'hard-light',
    'soft-light',
    'difference',
    'exclusion',
    'hue',
    'saturation',
    'color',
    'luminosity',
]

/**
 * Reads one operation after its code. A list never holds an unknown one:
 * the versions matched, and engines send the PDF for what a list lacks.
 */
export function readOperation(
    reader: ListReader,
    code: number,
    start: number,
    tables: OperationTables,
): Op {
    switch (code) {
        case 1:
            return { op: 'rect', rect: reader.rect(), color: reader.color() }
        case 2:
        case 10: {
            const rule = reader.rule()
            const paint = code === 2 ? reader.color() : reader.gradient()
            const path = reader.path()
            return {
                op: 'fill',
                rule,
                paint,
                ...path,
                source: reader.since(start),
            }
        }
        case 3:
        case 11: {
            const style = reader.strokeStyle()
            const paint = code === 3 ? reader.color() : reader.gradient()
            const { left, right, top, bottom, ...path } = reader.path()
            // Miters reach further than half the width.
            const reach = style.width * Math.max(1, style.miterLimit)
            return {
                op: 'stroke',
                style,
                paint,
                ...path,
                left: left - reach,
                right: right + reach,
                top: top - reach,
                bottom: bottom + reach,
                source: reader.since(start),
            }
        }
        case 4:
            return readGlyphs(reader, tables.faces)
        case 5: {
            const rule = reader.rule()
            const path = reader.path()
            return { op: 'clip', rule, ...path, source: reader.since(start) }
        }
        case 6:
            return { op: 'transform', matrix: reader.matrix() }
        case 7:
            return { op: 'layer', opacity: reader.f32(), blend: 'source-over' }
        case 8:
            return { op: 'pop' }
        case 9: {
            const resource = tables.resources[reader.count()]
            if (resource === undefined) throw new Error('missing resource')
            return { op: 'resource', resource, rect: reader.rect() }
        }
        case 16: {
            const resource = tables.resources[reader.count()]
            if (resource === undefined) throw new Error('missing resource')
            const rect = reader.rect()
            const cell = reader.rect()
            const step = [reader.f32(), reader.f32()] as const
            const area = reader.rect()
            return { op: 'tiles', resource, rect, cell, step, area }
        }
        case 14:
            return {
                op: 'layer',
                opacity: 1,
                blend: blendModes[reader.u8()] ?? 'source-over',
            }
        case 15: {
            const x = reader.f32()
            const y = reader.f32()
            const from = reader.offset
            const color = reader.color()
            const deviation = reader.f32()
            const rect = reader.rect()
            const cast = reader.path().path
            const key = String.fromCharCode(...reader.since(from))
            const { path, left, right, top, bottom } = reader.path()
            return {
                op: 'shadow',
                x,
                y,
                color,
                deviation,
                rect,
                cast,
                key,
                path,
                left: left + x,
                right: right + x,
                top: top + y,
                bottom: bottom + y,
                source: reader.since(start),
            }
        }
        default:
            throw new Error(`unknown draw operation ${code}`)
    }
}

function readGlyphs(reader: ListReader, faces: readonly Face[]): GlyphRun {
    const face = faces[reader.count()]
    if (face === undefined) throw new Error('missing font')
    const flags = reader.u8()
    const size = reader.f32()
    const baseline = reader.f32()
    const bold = (flags & 4) === 0 ? 0 : reader.f32()
    const area = (flags & 8) === 0 ? undefined : reader.turnedBox()
    const color = reader.color()
    const text = decodeText(reader.block())
    const ids: number[] = []
    const xs: number[] = []
    const ys: number[] | undefined = (flags & 1) === 0 ? undefined : []
    const count = reader.count()
    const scale = size / face.unitsPerEm
    let x = 0
    let top = baseline
    let bottom = baseline
    for (let index = 0; index < count; index++) {
        const id = reader.count() - 1
        ids.push(id)
        x += reader.signed()
        xs.push(x / GLYPH_UNITS)
        const raised = ys === undefined ? 0 : reader.signed() / GLYPH_UNITS
        ys?.push(raised)
        const outline = face.glyphs.get(id)
        if (outline === undefined && id >= 0) throw new Error('missing glyph')
        const y = baseline - raised
        top = Math.min(top, y - (outline?.ascent ?? 0) * scale - bold)
        bottom = Math.max(bottom, y - (outline?.descent ?? 0) * scale + bold)
    }
    const end = (x + reader.signed()) / GLYPH_UNITS
    const start = xs[0] ?? end
    return {
        op: 'glyphs',
        // Glyphs may reach a little out of their widths.
        left: Math.min(start, end) - size,
        right: Math.max(start, end) + size,
        top,
        bottom,
        face,
        size,
        baseline,
        bold,
        color,
        area,
        knockout: (flags & 2) !== 0,
        text,
        ids,
        xs,
        ys,
        end,
    }
}
