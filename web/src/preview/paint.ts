// Replays a decoded page on a canvas. Every decision about what to draw was
// made by the engine; this file only maps operations to Canvas 2D calls.
import { layerBands, opsInBand, resourceArea, uncutBand } from './damage.ts'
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
    StrokeStyle,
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
    #strip: Context | undefined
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
        function rows(band: Band): [top: number, bottom: number] {
            return [
                Math.max(0, Math.floor(band.top * scale) - 1),
                Math.min(height, Math.ceil(band.bottom * scale) + 1),
            ]
        }
        const [top, bottom] = rows(damage)
        if (bottom <= top) return
        const band = { top: top / scale, bottom: bottom / scale }
        const inBand = opsInBand(ops, band)
        const [first, last] = rows(uncutBand(inBand, band))
        // Browsers may rasterize a canvas on the page and one in memory
        // differently, so everything takes the way through memory.
        const detail = detailOf(scale)
        const drawn = scale * detail
        const size = { width: width * detail, height: (last - first) * detail }
        const strip = this.#stripSurface(size)
        strip.setTransform(...identity)
        strip.fillStyle = '#fff'
        strip.fillRect(0, 0, size.width, size.height)
        const matrix: Matrix = [drawn, 0, 0, drawn, 0, -first * detail]
        new Replay(this, strip, matrix, size).run(inBand)
        context.setTransform(...identity)
        context.drawImage(
            strip.canvas,
            0,
            (top - first) * detail,
            size.width,
            (bottom - top) * detail,
            0,
            top,
            width,
            bottom - top,
        )
    }

    /** Releases the pixels. */
    clear(): void {
        this.#strip = undefined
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
        let surface = this.#scaled.get(name)
        if (surface === undefined) {
            surface = createSurface(columns, rows)
            surface.imageSmoothingQuality = 'high'
            draw(surface)
            this.#scaled.set(name, surface, columns * rows * 4)
        }
        return surface
    }

    /** One canvas for all partial repaints; it only grows. */
    #stripSurface({ width, height }: Size): Context {
        const strip = this.#strip
        if (
            strip !== undefined &&
            strip.canvas.width === width &&
            strip.canvas.height >= height
        )
            return strip
        const surface = createSurface(width, height, { alpha: false })
        surface.imageSmoothingQuality = 'high'
        this.#strip = surface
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
            case 'resource':
                this.#resource(op.resource, op.rect)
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
