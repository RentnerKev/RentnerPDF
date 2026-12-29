// The parts of the Canvas 2D API the preview draws with. Typed by shape, so
// the package's declarations need no DOM types.

export type FillRule = 'nonzero' | 'evenodd'
export type LineCap = 'butt' | 'round' | 'square'
export type LineJoin = 'miter' | 'round' | 'bevel'

export interface MatrixInit {
    readonly a: number
    readonly b: number
    readonly c: number
    readonly d: number
    readonly e: number
    readonly f: number
}

export interface Path {
    moveTo(x: number, y: number): void
    lineTo(x: number, y: number): void
    quadraticCurveTo(cx: number, cy: number, x: number, y: number): void
    bezierCurveTo(
        ax: number,
        ay: number,
        bx: number,
        by: number,
        x: number,
        y: number,
    ): void
    rect(x: number, y: number, width: number, height: number): void
    closePath(): void
    addPath(path: Path, transform?: MatrixInit): void
}

export interface CanvasGradient {
    addColorStop(offset: number, color: string): void
}

/** An `ImageBitmap`. */
export interface Bitmap {
    readonly width: number
    readonly height: number
    close(): void
}

export interface Pixels {
    readonly data: Uint8ClampedArray<ArrayBuffer>
}

export interface Canvas {
    width: number
    height: number
    getContext(
        type: '2d',
        settings?: { readonly alpha?: boolean },
    ): Context | null
}

/** An image that a fill repeats. */
export interface Pattern {
    setTransform(matrix: {
        readonly a: number
        readonly b: number
        readonly c: number
        readonly d: number
        readonly e: number
        readonly f: number
    }): void
}

export interface Context {
    readonly canvas: Canvas
    fillStyle: string | CanvasGradient | Pattern
    strokeStyle: string | CanvasGradient
    globalAlpha: number
    globalCompositeOperation: string
    imageSmoothingQuality: 'low' | 'medium' | 'high'
    shadowColor: string
    shadowBlur: number
    shadowOffsetX: number
    lineWidth: number
    lineCap: LineCap
    lineJoin: LineJoin
    miterLimit: number
    lineDashOffset: number
    setLineDash(dash: readonly number[]): void
    setTransform(
        a: number,
        b: number,
        c: number,
        d: number,
        e: number,
        f: number,
    ): void
    save(): void
    restore(): void
    clip(path: Path, rule?: FillRule): void
    fill(path: Path, rule?: FillRule): void
    stroke(path: Path): void
    fillRect(x: number, y: number, width: number, height: number): void
    clearRect(x: number, y: number, width: number, height: number): void
    drawImage(image: Canvas | Bitmap, x: number, y: number): void
    drawImage(
        image: Canvas | Bitmap,
        x: number,
        y: number,
        width: number,
        height: number,
    ): void
    drawImage(
        image: Canvas | Bitmap,
        sourceX: number,
        sourceY: number,
        sourceWidth: number,
        sourceHeight: number,
        x: number,
        y: number,
        width: number,
        height: number,
    ): void
    getImageData(x: number, y: number, width: number, height: number): Pixels
    createLinearGradient(
        x1: number,
        y1: number,
        x2: number,
        y2: number,
    ): CanvasGradient
    createRadialGradient(
        x1: number,
        y1: number,
        r1: number,
        x2: number,
        y2: number,
        r2: number,
    ): CanvasGradient
    createConicGradient(angle: number, x: number, y: number): CanvasGradient
    createPattern(image: Canvas, repetition: 'repeat'): Pattern | null
}
