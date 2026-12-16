// The browser's canvas API as far as the preview uses it. It draws nothing:
// it records which fills, strokes and images reached a canvas.
import type { Canvas, Context, MatrixInit } from '../../preview/Types/canvas.ts'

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

export class FakeCanvas {
    /** The names of the drawing calls since the last reset. */
    readonly drawn: string[] = []
    readonly #context: Context
    width: number
    height: number

    constructor(width = 0, height = 0) {
        this.width = width
        this.height = height
        const { drawn } = this
        const target = { canvas: this } as Record<string, unknown>
        this.#context = new Proxy(target, {
            get: (fields, name: string) => {
                if (name in fields) return fields[name]
                if (name === 'getImageData')
                    return (_x: number, _y: number, w: number, h: number) => ({
                        data: new Uint8ClampedArray(w * h * 4),
                    })
                if (name.startsWith('create'))
                    return () => ({ addColorStop: () => undefined })
                return (first: unknown) => {
                    if (name !== 'setTransform')
                        drawn.push(
                            name === 'drawImage' && first instanceof FakeCanvas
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

export const canvas = (): FakeCanvas & Canvas => new FakeCanvas()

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
