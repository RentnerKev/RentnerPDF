// Replays a decoded page on a canvas. Every decision about what to draw was
// made by the engine; this file only maps operations to Canvas 2D calls.
import { layerBands, opsInBand, resourceArea } from './damage.ts'
import { createGradient } from './gradients.ts'
import { LruCache } from './lru.ts'
import { identity, invert, multiply } from './matrix.ts'
import { outlinePath } from './reader.ts'
import { browser, createSurface } from './surface.ts'
import type { Context, FillRule, Path } from './Types/canvas.types.ts'
import type {
    Band,
    GlyphRun,
    Gradient,
    Matrix,
    Op,
    RectTuple,
    Resource,
    Shadow,
    StrokeStyle,
    Tiles,
} from './Types/draw-list.types.ts'

type Scope =
    | { readonly kind: 'clip' }
    | { readonly kind: 'transform'; readonly matrix: Matrix }
    | {
          readonly kind: 'layer'
          readonly parent: Context
          readonly opacity: number
          readonly blend: string
          readonly mask: readonly Op[] | undefined
          readonly matrix: Matrix
          readonly size: Size
          /** The first row of the parent that the layer covers. */
          readonly top: number
      }

/** Scaled images and drawings to keep, in bytes. */
const SCALED_BYTES = 64 * 1024 * 1024
/**
 * Browsers smooth the edges of small shapes with few samples, which closes
 * the gaps inside small letters. Below this scale, pages are drawn with twice
 * the resolution and averaged.
 */
const DETAILED_BELOW = 2.5
/** Pixels of a blur that still look smooth when they are enlarged. */
const MAX_DEVIATION = 12
/** The longest side of a shadow's layer in pixels. */
const MAX_SHADOW_SIDE = 4096
/** The longest side of a repeated image in pixels. */
const MAX_TILE_SIDE = 4096
/** A crop of a large image would keep more pixels than the page has. */
const MAX_SCALED_PIXELS = 12_000_000

/** Drawn pixels per canvas pixel and direction. */
export function detailOf(scale: number): number {
    return scale < DETAILED_BELOW ? 2 : 1
}

/**
 * Paints pages. It keeps the canvases it needs in between and the scaled
 * pixels of images, so a repaint of a few lines costs little.
 */
export class PagePainter {
    #surface: Context | undefined
    readonly #scaled = new LruCache<Context>(SCALED_BYTES, 2)
    readonly #ids = new WeakMap<Resource, number>()
    #lastId = 0

    /** Paints a page, or the `damage` of a canvas that shows the last one. */
    paint(
        context: Context,
        ops: readonly Op[],
        scale: number,
        damage: Band = { top: 0, bottom: Infinity },
    ): void {
        const { width, height } = context.canvas
        // Whole pixels, so that old and new content never share one.
        const top = Math.max(0, Math.floor(damage.top * scale) - 1)
        const bottom = Math.min(height, Math.ceil(damage.bottom * scale) + 1)
        if (bottom <= top) return
        // Browsers may rasterize a canvas on the page and one in memory
        // differently, so everything takes the way through memory. Shapes are
        // drawn whole and at their place, because their edges look different
        // when they are cut or moved.
        const detail = detailOf(scale)
        const drawn = scale * detail
        const size = { width: width * detail, height: height * detail }
        const rows = [0, top * detail, size.width, (bottom - top) * detail]
        const [x, y, columns, count] = rows as [number, number, number, number]
        const surface = this.#pageSurface(size)
        surface.setTransform(...identity)
        surface.fillStyle = '#fff'
        surface.fillRect(x, y, columns, count)
        new Replay(this, surface, [drawn, 0, 0, drawn, 0, 0], size).run(
            opsInBand(ops, { top: top / scale, bottom: bottom / scale }),
        )
        context.setTransform(...identity)
        context.drawImage(
            surface.canvas,
            x,
            y,
            columns,
            count,
            0,
            top,
            width,
            bottom - top,
        )
    }

    /** Releases the pixels. */
    clear(): void {
        this.#surface = undefined
        this.#scaled.clear()
    }

    /** The pixels of `resource` at this place, drawn once by `draw`. */
    scaled(
        resource: Resource,
        place: readonly number[],
        [columns, rows]: readonly [number, number],
        draw: (surface: Context) => void,
    ): Context {
        let id = this.#ids.get(resource)
        if (id === undefined) {
            id = ++this.#lastId
            this.#ids.set(resource, id)
        }
        const version = resource.kind === 'pdf' ? resource.scale : 0
        const key = [id, version, ...place.map((value) => value.toFixed(3))]
        const name = key.join(' ')
        return this.kept(name, [columns, rows], draw)
    }

    /** The pixels with this name, drawn once by `draw`. */
    kept(
        name: string,
        [columns, rows]: readonly [number, number],
        draw: (surface: Context) => void,
    ): Context {
        let surface = this.#scaled.get(name)
        if (surface === undefined) {
            surface = createSurface(columns, rows)
            surface.imageSmoothingQuality = 'high'
            draw(surface)
            this.#scaled.set(name, surface, columns * rows * 4)
        }
        return surface
    }

    /** One canvas for all repaints of pages with this width; it only grows. */
    #pageSurface({ width, height }: Size): Context {
        const last = this.#surface
        if (last?.canvas.width === width && last.canvas.height >= height)
            return last
        const surface = createSurface(width, height, { alpha: false })
        surface.imageSmoothingQuality = 'high'
        this.#surface = surface
        return surface
    }
}

interface Size {
    readonly width: number
    readonly height: number
}

class Replay {
    readonly #painter: PagePainter
    #size: Size
    #context: Context
    #matrix: Matrix

    constructor(
        painter: PagePainter,
        context: Context,
        matrix: Matrix,
        size: Size,
    ) {
        this.#painter = painter
        this.#context = context
        this.#matrix = matrix
        this.#size = size
    }

    run(ops: readonly Op[]): void {
        const scopes: Scope[] = []
        const bands = layerBands(ops)
        for (const [index, op] of ops.entries()) {
            if (op.op === 'layer') {
                const rows = this.#rows(bands.get(index))
                scopes.push(this.#open(op.opacity, op.blend, undefined, rows))
            } else this.#draw(op, scopes)
        }
        while (scopes.length > 0) this.#pop(scopes.pop())
    }

    #draw(op: Exclude<Op, { op: 'layer' }>, scopes: Scope[]): void {
        const context = this.#context
        switch (op.op) {
            case 'rect':
                context.setTransform(...this.#matrix)
                context.fillStyle = op.color
                context.fillRect(...op.rect)
                break
            case 'glyphs':
                this.#glyphs(op)
                break
            case 'fill':
                if (typeof op.paint === 'string') {
                    context.setTransform(...this.#matrix)
                    context.fillStyle = op.paint
                    context.fill(op.path, op.rule)
                } else this.#gradientFill(op.paint, op.path, op.rule)
                break
            case 'stroke':
                if (typeof op.paint === 'string') {
                    context.setTransform(...this.#matrix)
                    context.strokeStyle = op.paint
                    stroke(context, op.style, op.path)
                } else this.#gradientStroke(op.paint, op.style, op.path)
                break
            case 'shadow':
                this.#shadow(op)
                break
            case 'resource':
                this.#resource(op.resource, op.rect)
                break
            case 'tiles':
                this.#tiles(op)
                break
            case 'clip':
                context.save()
                context.setTransform(...this.#matrix)
                context.clip(op.path, op.rule)
                scopes.push({ kind: 'clip' })
                break
            case 'transform':
                scopes.push({ kind: 'transform', matrix: this.#matrix })
                this.#matrix = multiply(this.#matrix, op.matrix)
                break
            case 'mask':
                scopes.push(this.#open(1, 'source-over', op.ops))
                break
            case 'pop':
                this.#pop(scopes.pop())
        }
    }

    #open(
        opacity: number,
        blend: string,
        mask: readonly Op[] | undefined,
        [top, bottom]: readonly [top: number, bottom: number] = [
            0,
            this.#size.height,
        ],
    ): Scope {
        const scope: Scope = {
            kind: 'layer',
            parent: this.#context,
            opacity,
            blend,
            mask,
            matrix: this.#matrix,
            size: this.#size,
            top,
        }
        this.#matrix = multiply([1, 0, 0, 1, 0, -top], this.#matrix)
        this.#size = { width: this.#size.width, height: bottom - top }
        this.#context = this.#layer()
        return scope
    }

    /** The rows of a layer whose content covers `band`, at least one. */
    #rows(band: Band | undefined): [top: number, bottom: number] {
        const { height } = this.#size
        const [, b, c, d, , f] = this.#matrix
        if (band === undefined || b !== 0 || c !== 0 || d <= 0)
            return [0, height]
        // Like the rows of a page, so that no shape is cut.
        const top = Math.floor(d * band.top + f) - 1
        const bottom = Math.ceil(d * band.bottom + f) + 1
        const first = Math.min(Math.max(0, top), height - 1)
        return [first, Math.min(Math.max(first + 1, bottom), height)]
    }

    #layer(): Context {
        const layer = createSurface(this.#size.width, this.#size.height)
        layer.imageSmoothingQuality = 'high'
        return layer
    }

    #pop(scope: Scope | undefined): void {
        if (scope === undefined) return
        if (scope.kind === 'clip') {
            this.#context.restore()
            return
        }
        if (scope.kind === 'transform') {
            this.#matrix = scope.matrix
            return
        }
        const layer = this.#context
        if (scope.mask !== undefined) {
            const mask = this.#layer()
            new Replay(this.#painter, mask, scope.matrix, this.#size).run(
                scope.mask,
            )
            layer.setTransform(...identity)
            layer.globalCompositeOperation = 'destination-in'
            layer.drawImage(mask.canvas, 0, 0)
        }
        this.#context = scope.parent
        this.#matrix = scope.matrix
        this.#size = scope.size
        this.#composite(layer, scope.opacity, scope.blend, scope.top)
    }

    #composite(
        layer: Context,
        opacity: number,
        blend: string,
        top: number,
    ): void {
        const context = this.#context
        context.setTransform(...identity)
        context.globalAlpha = opacity
        context.globalCompositeOperation = blend
        context.drawImage(layer.canvas, 0, top)
        context.globalAlpha = 1
        context.globalCompositeOperation = 'source-over'
    }

    #glyphs(run: GlyphRun): void {
        const context = this.#context
        const [a, b, c, d, e, f] = this.#matrix
        const scale = run.size / run.face.unitsPerEm
        context.fillStyle = run.color
        if (run.bold > 0) {
            context.strokeStyle = run.color
            context.lineWidth = run.bold / scale
            context.lineCap = 'butt'
            context.lineJoin = 'round'
            context.miterLimit = 10
            context.setLineDash([])
        }
        const joined = run.knockout ? new browser.Path2D() : undefined
        for (let index = 0; index < run.ids.length; index++) {
            const outline = run.face.glyphs.get(run.ids[index] ?? -1)
            if (outline === undefined || outline.verbs.length === 0) continue
            const x = run.xs[index] ?? 0
            const y = run.baseline - (run.ys?.[index] ?? 0)
            const path = outlinePath(outline)
            if (joined !== undefined) {
                const place = { a: scale, b: 0, c: 0, d: -scale, e: x, f: y }
                joined.addPath(path, place)
                continue
            }
            context.setTransform(
                a * scale,
                b * scale,
                -c * scale,
                -d * scale,
                a * x + c * y + e,
                b * x + d * y + f,
            )
            context.fill(path)
            if (run.bold > 0) context.stroke(path)
        }
        if (joined !== undefined) {
            context.setTransform(...this.#matrix)
            context.fill(joined)
        }
    }

    /**
     * The shadow of a path has the same blur in all directions of the canvas.
     * A layer in the coordinates of the box lets a transform stretch it, and
     * a strong blur needs fewer pixels there. Equal shadows share the layer.
     */
    #shadow({ x, y, color, deviation, rect, cast, path, key }: Shadow): void {
        const [left, top, width, height] = rect
        const matrix = multiply(this.#matrix, [1, 0, 0, 1, x, y])
        const [a, b, c, d] = matrix
        const scale = Math.min(
            Math.max(Math.hypot(a, b), Math.hypot(c, d)),
            MAX_DEVIATION / deviation,
            MAX_SHADOW_SIDE / Math.max(width, height),
        )
        const columns = Math.ceil(width * scale)
        const rows = Math.ceil(height * scale)
        if (columns <= 0 || rows <= 0) return
        const layer = this.#painter.kept(
            `${scale} ${key}`,
            [columns, rows],
            (target) => {
                // Far enough outside, so that only the shadow is on the layer.
                const far = columns + Math.ceil((4 * deviation + 2) * scale)
                const originX = -left * scale - far
                target.setTransform(scale, 0, 0, scale, originX, -top * scale)
                target.shadowOffsetX = far
                target.shadowBlur = 2 * deviation * scale
                target.shadowColor = color
                target.fill(cast, 'evenodd')
            },
        )
        const context = this.#context
        context.save()
        context.setTransform(...matrix)
        context.clip(path, 'evenodd')
        context.drawImage(
            layer.canvas,
            left,
            top,
            columns / scale,
            rows / scale,
        )
        context.restore()
    }

    #gradientFill(gradient: Gradient, path: Path, rule: FillRule): void {
        const context = this.#context
        const inverse = invert(gradient.transform)
        if (inverse === undefined) return
        // The gradient has its own coordinates: draw in them, with the path
        // moved the other way.
        const moved = new browser.Path2D()
        moved.addPath(path, inverse)
        context.setTransform(...multiply(this.#matrix, gradient.transform))
        context.fillStyle = createGradient(context, gradient)
        context.globalAlpha = gradient.opacity
        // eslint-disable-next-line unicorn/no-array-fill-with-reference-type -- a canvas
        context.fill(moved, rule)
        context.globalAlpha = 1
    }

    #gradientStroke(gradient: Gradient, style: StrokeStyle, path: Path): void {
        const matrix = multiply(this.#matrix, gradient.transform)
        const inverse = invert(matrix)
        if (inverse === undefined) return
        const layer = this.#layer()
        const canvas = new browser.Path2D()
        canvas.rect(0, 0, this.#size.width, this.#size.height)
        const everything = new browser.Path2D()
        everything.addPath(canvas, inverse)
        layer.setTransform(...this.#matrix)
        layer.strokeStyle = '#000'
        stroke(layer, style, path)
        layer.globalCompositeOperation = 'source-in'
        layer.setTransform(...matrix)
        layer.fillStyle = createGradient(layer, gradient)
        // eslint-disable-next-line unicorn/no-array-fill-with-reference-type -- a canvas
        layer.fill(everything)
        this.#composite(layer, gradient.opacity, 'source-over', 0)
    }

    /**
     * Draws an image or drawing. Scaling an image with high quality or
     * drawing an emoji can take longer than the rest of the page, so the
     * pixels are kept for the next revision.
     */
    #resource(resource: Resource, rect: RectTuple): void {
        const [a, b, c, d, e, f] = this.#matrix
        const [x, y, width, height] = resourceArea(resource, rect)
        const left = Math.floor(a * x + e)
        const top = Math.floor(d * y + f)
        const columns = Math.ceil(a * (x + width) + e) - left
        const rows = Math.ceil(d * (y + height) + f) - top
        const isAligned = b === 0 && c === 0 && a > 0 && d > 0
        if (!isAligned || columns * rows > MAX_SCALED_PIXELS) {
            this.#draws(resource, rect)
            return
        }
        if (columns <= 0 || rows <= 0) return
        const matrix: Matrix = [a, 0, 0, d, e - left, f - top]
        const surface = this.#painter.scaled(
            resource,
            [a, d, a * x + e - left, d * y + f - top, rect[2], rect[3]],
            [columns, rows],
            (target) => {
                const size = { width: columns, height: rows }
                new Replay(this.#painter, target, matrix, size).#draws(
                    resource,
                    rect,
                )
            },
        )
        const context = this.#context
        context.setTransform(...identity)
        context.drawImage(surface.canvas, left, top)
    }

    /** Fills the area with a pattern of the resource and its gap. */
    #tiles({ resource, rect, cell, step, area }: Tiles): void {
        const [left, top, width, height] = rect
        const [x, y, cellWidth, cellHeight] = cell
        const drawing = [left - x, top - y, width, height] as const
        const [a, b, c, d] = this.#matrix
        // Whole pixels, so that no line shows between the images.
        const [columns, rows] = [
            step[0] * Math.hypot(a, b),
            step[1] * Math.hypot(c, d),
        ].map((side) =>
            Math.min(Math.max(1, Math.round(side)), MAX_TILE_SIDE),
        ) as [number, number]
        const scale: Matrix = [columns / step[0], 0, 0, rows / step[1], 0, 0]
        const tile = this.#painter.scaled(
            resource,
            [...scale, ...drawing, cellWidth, cellHeight, columns, rows],
            [columns, rows],
            (target) => {
                const size = { width: columns, height: rows }
                const replay = new Replay(this.#painter, target, scale, size)
                const isCut = cellWidth < width || cellHeight < height
                if (isCut) {
                    const path = new browser.Path2D()
                    path.rect(0, 0, cellWidth, cellHeight)
                    target.save()
                    target.setTransform(...scale)
                    target.clip(path)
                }
                replay.#draws(resource, drawing)
                if (isCut) target.restore()
            },
        )
        const context = this.#context
        const pattern = context.createPattern(tile.canvas, 'repeat')
        if (pattern === null) return
        const toPage = { a: 1 / scale[0], b: 0, c: 0, d: 1 / scale[3] }
        pattern.setTransform({ ...toPage, e: x, f: y })
        context.setTransform(...this.#matrix)
        context.fillStyle = pattern
        context.fillRect(...area)
    }

    #draws(resource: Resource, rect: RectTuple): void {
        const context = this.#context
        if (resource.kind !== 'graphic') {
            if (resource.bitmap === undefined) return
            context.setTransform(...this.#matrix)
            context.drawImage(resource.bitmap, ...rect)
            return
        }
        const outer = this.#matrix
        const [x, y, width, height] = rect
        const area = new browser.Path2D()
        area.rect(...resource.area)
        this.#matrix = multiply(outer, [
            width / resource.width,
            0,
            0,
            height / resource.height,
            x,
            y,
        ])
        context.save()
        context.setTransform(...this.#matrix)
        context.clip(area)
        this.run(resource.ops)
        context.restore()
        this.#matrix = outer
    }
}

function stroke(context: Context, style: StrokeStyle, path: Path): void {
    if (style.width <= 0) return
    context.lineWidth = style.width
    context.lineCap = style.cap
    context.lineJoin = style.join
    context.miterLimit = style.miterLimit
    context.setLineDash(style.dash)
    context.lineDashOffset = style.dashOffset
    context.stroke(path)
}
