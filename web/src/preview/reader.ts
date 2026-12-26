// Reads the values of a draw list: the counterpart of
// `core/src/preview/sink.rs`.
import type { PdfPageBox, PdfTextBox } from '../viewer/Types/viewer.types.ts'
import type { FillRule, Path } from './Types/canvas.types.ts'
import type {
    Extent,
    Gradient,
    GradientShape,
    Matrix,
    Outline,
    RectTuple,
    Rgba,
    StrokeStyle,
} from './Types/draw-list.types.ts'
import { browser } from './surface.ts'

/** Points that follow each verb: move, line, quadratic, cubic, close. */
const pointsOf = [1, 1, 2, 3, 0]

const utf8 = /* @__PURE__ */ new TextDecoder()

export function decodeText(bytes: Uint8Array): string {
    return utf8.decode(bytes)
}

export function cssColor([r, g, b, a]: Rgba): string {
    return a === 255 ? `rgb(${r},${g},${b})` : `rgba(${r},${g},${b},${a / 255})`
}

export class ListReader {
    readonly #bytes: Uint8Array<ArrayBuffer>
    readonly #view: DataView
    #offset = 0

    constructor(bytes: Uint8Array<ArrayBuffer>) {
        this.#bytes = bytes
        this.#view = new DataView(
            bytes.buffer,
            bytes.byteOffset,
            bytes.byteLength,
        )
    }

    get offset(): number {
        return this.#offset
    }

    get done(): boolean {
        return this.#offset >= this.#bytes.length
    }

    u8(): number {
        return this.#view.getUint8(this.#offset++)
    }

    u16(): number {
        this.#offset += 2
        return this.#view.getUint16(this.#offset - 2, true)
    }

    f32(): number {
        this.#offset += 4
        return this.#view.getFloat32(this.#offset - 4, true)
    }

    count(): number {
        let value = 0
        for (let factor = 1; ; factor *= 128) {
            const byte = this.u8()
            value += (byte & 0x7f) * factor
            if (byte < 0x80) return value
        }
    }

    signed(): number {
        const value = this.count()
        return value % 2 === 0 ? value / 2 : -(value + 1) / 2
    }

    take(length: number): Uint8Array<ArrayBuffer> {
        // `subarray` would return fewer bytes than a truncated list promises.
        if (length > this.#bytes.length - this.#offset)
            throw new RangeError('the preview ended early')
        this.#offset += length
        return this.#bytes.subarray(this.#offset - length, this.#offset)
    }

    block(): Uint8Array<ArrayBuffer> {
        return this.take(this.count())
    }

    text(): string {
        return decodeText(this.block())
    }

    hex(length: number): string {
        let hex = ''
        for (const byte of this.take(length))
            hex += byte.toString(16).padStart(2, '0')
        return hex
    }

    list<T>(read: () => T): T[] {
        const items: T[] = []
        const count = this.count()
        for (let index = 0; index < count; index++) items.push(read())
        return items
    }

    rgba(): Rgba {
        return [this.u8(), this.u8(), this.u8(), this.u8()]
    }

    color(): string {
        return cssColor(this.rgba())
    }

    rect(): RectTuple {
        return [this.f32(), this.f32(), this.f32(), this.f32()]
    }

    box(): PdfPageBox {
        const [x, y, width, height] = this.rect()
        return { x, y, width, height }
    }

    /** A box and its angle. */
    turnedBox(): PdfTextBox {
        return { ...this.box(), angle: this.f32() }
    }

    matrix(): Matrix {
        return [...this.rect(), this.f32(), this.f32()]
    }

    rule(): FillRule {
        return this.u8() === 1 ? 'evenodd' : 'nonzero'
    }

    /** The bytes from `start` up to the current position. */
    since(start: number): Uint8Array {
        return this.#bytes.subarray(start, this.#offset)
    }

    path(): Extent & { path: Path; isBox: boolean } {
        const path = new browser.Path2D()
        const count = this.count()
        const low: [x: number, y: number] = [Infinity, Infinity]
        const high: [x: number, y: number] = [-Infinity, -Infinity]
        let axis: 0 | 1 = 0
        const next = () => {
            const value = this.f32()
            low[axis] = Math.min(low[axis], value)
            high[axis] = Math.max(high[axis], value)
            axis = axis === 0 ? 1 : 0
            return value
        }
        let isBox = true
        let [x, y] = [0, 0]
        for (let index = 0; index < count; index++) {
            const verb = this.u8()
            if (verb < 2) {
                const [nextX, nextY] = [next(), next()]
                isBox &&= verb === 0 || nextX === x || nextY === y
                x = nextX
                y = nextY
                if (verb === 0) path.moveTo(x, y)
                else path.lineTo(x, y)
            } else {
                isBox &&= verb === 4
                trace(path, verb, next)
            }
        }
        const [left, top] = low
        const [right, bottom] = high
        return { path, left, right, top, bottom, isBox }
    }

    outline(): Outline {
        const verbs = new Uint8Array(this.count())
        const scale = 2 ** -this.u8()
        const points: number[] = []
        let x = 0
        let y = 0
        let descent = 0
        let ascent = 0
        for (let index = 0; index < verbs.length; index++) {
            const verb = this.u8()
            verbs[index] = verb
            for (let point = 0; point < (pointsOf[verb] ?? 0); point++) {
                x += this.signed()
                y += this.signed()
                points.push(x * scale, y * scale)
                descent = Math.min(descent, y * scale)
                ascent = Math.max(ascent, y * scale)
            }
        }
        return {
            verbs,
            points: Float32Array.from(points),
            descent,
            ascent,
            path: undefined,
        }
    }

    strokeStyle(): StrokeStyle {
        const width = this.f32()
        const cap = (['butt', 'round', 'square'] as const)[this.u8()] ?? 'butt'
        const join =
            (['miter', 'round', 'bevel'] as const)[this.u8()] ?? 'miter'
        const miterLimit = this.f32()
        const dash = this.list(() => this.f32())
        const dashOffset = dash.length > 0 ? this.f32() : 0
        return { width, cap, join, miterLimit, dash, dashOffset }
    }

    gradient(): Gradient {
        const opacity = this.f32()
        const transform = this.matrix()
        const spread =
            (['pad', 'reflect', 'repeat'] as const)[this.u8()] ?? 'pad'
        const shape = this.#shape()
        const stops = this.list(() => ({
            offset: this.f32(),
            color: this.rgba(),
        }))
        return { opacity, transform, spread, shape, stops }
    }

    #shape(): GradientShape {
        const kind = this.u8()
        if (kind === 0) return { kind: 'linear', line: this.rect() }
        if (kind === 1)
            return {
                kind: 'radial',
                from: [this.f32(), this.f32(), this.f32()],
                to: [this.f32(), this.f32(), this.f32()],
            }
        return {
            kind: 'sweep',
            center: [this.f32(), this.f32()],
            angles: [this.f32(), this.f32()],
        }
    }
}

function trace(path: Path, verb: number, next: () => number): void {
    if (verb === 0) path.moveTo(next(), next())
    else if (verb === 1) path.lineTo(next(), next())
    else if (verb === 2) path.quadraticCurveTo(next(), next(), next(), next())
    else if (verb === 3)
        path.bezierCurveTo(next(), next(), next(), next(), next(), next())
    else path.closePath()
}

/** The outline as a path, built when the glyph is first drawn. */
export function outlinePath(outline: Outline): Path {
    if (outline.path !== undefined) return outline.path
    const path = new browser.Path2D()
    let index = 0
    function next() {
        return outline.points[index++] ?? 0
    }
    for (const verb of outline.verbs) trace(path, verb, next)
    outline.path = path
    return path
}
