import type {
    PdfFormField,
    PdfPageComment,
    PdfOutlineItem,
    PdfPageBox,
    PdfPageLink,
    PdfPageSize,
    PdfTextBox,
    PdfTextRun,
} from '../../viewer/Types/viewer.types.ts'
import type {
    Bitmap,
    FillRule,
    LineCap,
    LineJoin,
    Path,
} from './canvas.types.ts'

export type Matrix = readonly [
    a: number,
    b: number,
    c: number,
    d: number,
    e: number,
    f: number,
]

export type RectTuple = readonly [
    x: number,
    y: number,
    width: number,
    height: number,
]

/** Channels and alpha, 0 to 255. */
export type Rgba = readonly [r: number, g: number, b: number, a: number]

export interface StrokeStyle {
    readonly width: number
    readonly cap: LineCap
    readonly join: LineJoin
    readonly miterLimit: number
    readonly dash: readonly number[]
    readonly dashOffset: number
}

export interface GradientStop {
    readonly offset: number
    readonly color: Rgba
}

export type GradientShape =
    | {
          readonly kind: 'linear'
          readonly line: readonly [
              x1: number,
              y1: number,
              x2: number,
              y2: number,
          ]
      }
    | {
          readonly kind: 'radial'
          readonly from: readonly [x: number, y: number, r: number]
          readonly to: readonly [x: number, y: number, r: number]
      }
    | {
          readonly kind: 'sweep'
          readonly center: readonly [x: number, y: number]
          /** Degrees, clockwise from the x axis. */
          readonly angles: readonly [start: number, end: number]
      }

export interface Gradient {
    readonly opacity: number
    readonly transform: Matrix
    readonly spread: 'pad' | 'reflect' | 'repeat'
    readonly shape: GradientShape
    readonly stops: readonly GradientStop[]
}

export interface Outline {
    /** Verbs 0 move, 1 line, 2 quadratic, 3 cubic, 4 close. */
    readonly verbs: Uint8Array
    readonly points: Float32Array
    /** Lowest and highest point, in font units above the baseline. */
    readonly descent: number
    readonly ascent: number
    /** Built when the glyph is first drawn. */
    path: Path | undefined
}

/** A face with the glyph outlines seen so far; shared by all revisions. */
export interface Face {
    readonly key: string
    unitsPerEm: number
    /** The box of selectable text around the baseline, in ems. */
    ascent: number
    descent: number
    readonly glyphs: Map<number, Outline>
}

/** The vertical extent of what an operation draws, in points. */
export interface Band {
    readonly top: number
    readonly bottom: number
}

/** Where an operation draws, before the transforms around it. */
export interface Extent extends Band {
    readonly left: number
    readonly right: number
}

interface PathOp extends Extent {
    readonly path: Path
    /** The encoded operation; equal bytes draw the same. */
    readonly source: Uint8Array
}

/** A soft shadow. Its paths are relative to its place, with the even-odd rule. */
export interface Shadow extends PathOp {
    readonly op: 'shadow'
    /** Where the shadow is visible. */
    readonly path: Path
    readonly x: number
    readonly y: number
    readonly color: string
    /** The standard deviation of the blur. */
    readonly deviation: number
    /** What the shadow covers. */
    readonly rect: RectTuple
    /** What casts the shadow. */
    readonly cast: Path
    /** The same for shadows that only differ in where they are visible. */
    readonly key: string
}

export interface GlyphRun extends Extent {
    readonly op: 'glyphs'
    readonly face: Face
    readonly size: number
    readonly baseline: number
    /** The width of the stroke that thickens a synthetic bold. */
    readonly bold: number
    readonly color: string
    /** Glyphs paint as one shape, so overlaps do not darken. */
    readonly knockout: boolean
    readonly text: string
    /** Glyph IDs; -1 for the place of a color glyph. */
    readonly ids: readonly number[]
    readonly xs: readonly number[]
    readonly ys: readonly number[] | undefined
    /** Where the run ends on the baseline. */
    readonly end: number
    /** The place of the text on the page if a transform moves it. */
    readonly area: PdfTextBox | undefined
}

/** The operations of an SVG drawing or a color glyph. */
export interface Graphic {
    readonly kind: 'graphic'
    readonly width: number
    readonly height: number
    /** What it may draw on. A color glyph reaches out of its square. */
    readonly area: RectTuple
    readonly ops: readonly Op[]
}

export interface Picture {
    readonly kind: 'picture'
    readonly bitmap: Bitmap
    /**
     * Pixels per point that a letterhead from the engine was requested with;
     * an image has all of its pixels.
     */
    scale: number
}

/** A letterhead page this browser draws for the current zoom. */
export interface PdfPicture {
    readonly kind: 'pdf'
    readonly page: number
    readonly file: Uint8Array<ArrayBuffer>
    bitmap: Bitmap | undefined
    /** Pixels per point that the bitmap was drawn for. */
    scale: number
}

export type Resource = Graphic | Picture | PdfPicture

/** A resource repeated behind a box. */
export interface Tiles {
    readonly op: 'tiles'
    readonly resource: Resource
    /** The first one at the top left. */
    readonly rect: RectTuple
    /** What is repeated of it: all, or a part that it covers. */
    readonly cell: RectTuple
    /** How far the next ones are to the right and below. */
    readonly step: readonly [x: number, y: number]
    /** What they cover. */
    readonly area: RectTuple
}

export type Op =
    | { readonly op: 'rect'; readonly rect: RectTuple; readonly color: string }
    | (PathOp & {
          readonly op: 'fill'
          readonly rule: FillRule
          readonly paint: string | Gradient
      })
    | (PathOp & {
          readonly op: 'stroke'
          readonly style: StrokeStyle
          readonly paint: string | Gradient
      })
    | Shadow
    | GlyphRun
    | (PathOp & { readonly op: 'clip'; readonly rule: FillRule })
    | { readonly op: 'transform'; readonly matrix: Matrix }
    | {
          readonly op: 'layer'
          readonly opacity: number
          /** A canvas composite operation. */
          readonly blend: string
      }
    | { readonly op: 'mask'; readonly ops: readonly Op[] }
    | { readonly op: 'pop' }
    | {
          readonly op: 'resource'
          readonly resource: Resource
          readonly rect: RectTuple
      }
    | Tiles

/** A visible fragment of an element with an `id` or `data-*` attributes. */
export interface PageElement extends PdfPageBox {
    readonly id?: string
    /** Puts the unit square on a turned element inside of its box. */
    readonly shape?: Matrix
    /** Attribute names in the form of `HTMLElement.dataset`. */
    readonly dataset: Readonly<Record<string, string>>
}

export interface PreviewPage {
    readonly hash: string
    readonly ops: readonly Op[]
    readonly links: readonly PdfPageLink[]
    /** In paint order: an element comes before those inside of it. */
    readonly elements: readonly PageElement[]
    readonly fields: readonly PdfFormField[]
    /** Text inside of SVG images. */
    readonly texts: readonly PdfTextRun[]
    /** The texts of notes at their icons. */
    readonly comments: readonly PdfPageComment[]
    readonly resources: ReadonlyMap<string, Resource>
    /** The size of the encoded page. */
    readonly bytes: number
}

export interface PreviewOutline {
    readonly hash: string
    readonly items: readonly PdfOutlineItem[]
}

/** One answer of the engine: the document's shape and some of its pages. */
export interface DrawList {
    readonly sizes: readonly PdfPageSize[]
    readonly outline: PreviewOutline
    readonly pages: ReadonlyMap<number, PreviewPage>
}

/** The page's own numbering of what its operations refer to. */
export interface OperationTables {
    readonly faces: readonly Face[]
    readonly resources: readonly Resource[]
}
