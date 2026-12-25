// The drawing operations of a page or graphic.
import { decodeText, type ListReader } from './reader.ts'
import type { Face, GlyphRun, Op, Resource } from './Types/draw-list.types.ts'

/** Glyph positions are multiples of 1/256 point. */
const GLYPH_UNITS = 256

/** The page's own numbering of what its operations refer to. */
export interface OperationTables {
    readonly faces: readonly Face[]
    readonly resources: readonly Resource[]
}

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
            const { top, bottom, ...path } = reader.path()
            // Miters reach further than half the width.
            const reach = style.width * Math.max(1, style.miterLimit)
            return {
                op: 'stroke',
                style,
                paint,
                ...path,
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
        case 14:
            return {
                op: 'layer',
                opacity: 1,
                blend: blendModes[reader.u8()] ?? 'source-over',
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
    return {
        op: 'glyphs',
        top,
        bottom,
        face,
        size,
        baseline,
        bold,
        color,
        knockout: (flags & 2) !== 0,
        text,
        ids,
        xs,
        ys,
        end,
    }
}
