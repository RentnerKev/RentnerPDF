// The browser's canvas API as far as the preview uses it. It draws nothing:
// it records which fills, strokes and images reached a canvas.
import type {
    Canvas,
    Context,
    MatrixInit,
} from '../../preview/Types/canvas.types.ts'

export class FakePath {
    readonly calls: string[] = []
    moveTo = (...point: number[]) => this.calls.push(`M${point.join(' ')}`)
    lineTo = (...point: number[]) => this.calls.push(`L${point.join(' ')}`)
    quadraticCurveTo = (...points: number[]) =>
        this.calls.push(`Q${points.join(' ')}`)
    bezierCurveTo = (...points: number[]) =>
        this.calls.push(`C${points.join(' ')}`)
    rect = (...box: number[]) => this.calls.push(`R${box.join(' ')}`)
    closePath = () => this.calls.push('Z')
    addPath = (path: FakePath, _transform?: MatrixInit) =>
        this.calls.push(...path.calls)
}

/** One canvas call with the settings that applied to it. */
export interface DrawCall {
    readonly name: string
    readonly args: readonly unknown[]
    readonly transform: readonly number[]
    readonly settings: Readonly<Record<string, unknown>>
}

export class FakeGradient {
    readonly stops: [offset: number, color: string][] = []
    constructor(
        readonly kind: string,
        readonly geometry: readonly number[],
    ) {}
    addColorStop = (offset: number, color: string) =>
        this.stops.push([offset, color])
}

export class FakePattern {
    matrix: MatrixInit | undefined
    constructor(
        readonly image: FakeCanvas,
        readonly repetition: string,
    ) {}
    setTransform = (matrix: MatrixInit) => (this.matrix = matrix)
}

export class FakeCanvas {
    /** The names of the drawing calls since the last reset. */
    readonly drawn: string[] = []
    /** Every call in detail, also after a reset. */
    readonly calls: DrawCall[] = []
    readonly #context: Context
    width: number
    height: number

    constructor(width = 0, height = 0) {
        this.width = width
        this.height = height
        const { drawn } = this
        const target = { canvas: this } as Record<string, unknown>
        let transform: readonly number[] = [1, 0, 0, 1, 0, 0]
        this.#context = new Proxy(target, {
            get: (fields, name: string) => {
                if (name in fields) return fields[name]
                if (name === 'getImageData')
                    return (_x: number, _y: number, w: number, h: number) => ({
                        data: new Uint8ClampedArray(w * h * 4),
                    })
                if (name === 'createPattern')
                    return (image: FakeCanvas, repetition: string) =>
                        new FakePattern(image, repetition)
                if (name.startsWith('create'))
                    return (...geometry: number[]) =>
                        new FakeGradient(name, geometry)
                return (...args: unknown[]) => {
                    if (name === 'setTransform') {
                        transform = args as number[]
                        return
                    }
                    const { canvas: _canvas, ...settings } = fields
                    this.calls.push({ name, args, transform, settings })
                    drawn.push(
                        name === 'drawImage' && args[0] instanceof FakeCanvas
                            ? 'drawCanvas'
                            : name,
                    )
                }
            },
            set: (fields, name: string, value) => {
                fields[name] = value
                return true
            },
        }) as unknown as Context
    }

    getContext = () => this.#context

    /** The calls since the last `take`. */
    take(): string[] {
        return this.drawn.splice(0)
    }
}

export function canvas(): FakeCanvas & Canvas {
    return new FakeCanvas()
}

/** Every bitmap decoded so far. */
export const bitmaps: { width: number; height: number; size: number }[] = []

const fakes = {
    Path2D: FakePath,
    OffscreenCanvas: FakeCanvas,
    createImageBitmap: async (source: Blob) => {
        const bitmap = {
            width: 10,
            height: 10,
            size: source.size,
            close: () => undefined,
        }
        bitmaps.push(bitmap)
        return bitmap
    },
}

/** Installs the canvas API; the result removes it. */
export function installFakeCanvas(): () => void {
    Object.assign(globalThis, fakes)
    return () => {
        for (const name of Object.keys(fakes))
            Reflect.deleteProperty(globalThis, name)
    }
}
