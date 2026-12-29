// How the live preview replays drawing operations on a canvas. The browser
// checks in tests/e2e/fixtures/vite-preview compare the resulting pixels.
import { afterAll, beforeAll, describe, expect, test } from 'bun:test'
import { createGradient } from '../../preview/gradients.ts'
import { invert, multiply } from '../../preview/matrix.ts'
import { PagePainter } from '../../preview/paint.ts'
import type {
    Face,
    GlyphRun,
    Gradient,
    Graphic,
    Matrix,
    Op,
    Picture,
    Shadow,
    StrokeStyle,
} from '../../preview/Types/draw-list.types.ts'
import {
    canvas,
    FakeCanvas,
    type FakeGradient,
    FakePath,
    type FakePattern,
    installFakeCanvas,
} from './fake-canvas.ts'

let removeFakeCanvas: () => void
beforeAll(() => {
    removeFakeCanvas = installFakeCanvas()
})
afterAll(() => removeFakeCanvas())

const red = [255, 0, 0, 255] as const
const blue = [0, 0, 255, 255] as const

function gradient(changes: Partial<Gradient>): Gradient {
    return {
        opacity: 1,
        transform: [1, 0, 0, 1, 0, 0],
        spread: 'pad',
        shape: { kind: 'linear', line: [0, 0, 10, 0] },
        stops: [
            { offset: 0, color: red },
            { offset: 1, color: blue },
        ],
        ...changes,
    }
}

function create(changes: Partial<Gradient>): FakeGradient {
    return createGradient(
        canvas().getContext(),
        gradient(changes),
    ) as unknown as FakeGradient
}

describe('gradients', () => {
    test('a padded linear gradient keeps its line and its stops', () => {
        const { kind, geometry, stops } = create({
            stops: [
                { offset: 0.25, color: red },
                { offset: 1, color: [0, 0, 255, 51] },
            ],
        })
        expect(kind).toBe('createLinearGradient')
        expect(geometry).toEqual([0, 0, 10, 0])
        expect(stops).toEqual([
            [0.25, 'rgb(255,0,0)'],
            [1, 'rgba(0,0,255,0.2)'],
        ])
    })

    test('a repeated linear gradient continues to both sides', () => {
        const { geometry, stops } = create({ spread: 'repeat' })
        // 16 periods of 10 points on each side.
        expect(geometry).toEqual([-160, 0, 160, 0])
        expect(stops).toHaveLength(64)
        expect(stops.slice(0, 3)).toEqual([
            [0, 'rgb(255,0,0)'],
            [1 / 32, 'rgb(0,0,255)'],
            [1 / 32, 'rgb(255,0,0)'],
        ])
        expect(stops.at(-1)).toEqual([1, 'rgb(0,0,255)'])
    })

    test('a reflected gradient turns every second period around', () => {
        const { stops } = create({ spread: 'reflect' })
        const colors = stops.map(([, color]) => color)
        expect(colors.slice(0, 4)).toEqual([
            'rgb(255,0,0)',
            'rgb(0,0,255)',
            'rgb(0,0,255)',
            'rgb(255,0,0)',
        ])
        const offsets = stops.map(([offset]) => offset)
        expect(offsets).toEqual(offsets.toSorted((a, b) => a - b))
    })

    test('a repeated radial gradient grows its outer circle', () => {
        const shape = {
            kind: 'radial',
            from: [5, 5, 0],
            to: [5, 5, 2],
        } as const
        expect(create({ shape }).geometry).toEqual([5, 5, 0, 5, 5, 2])
        const { kind, geometry, stops } = create({ shape, spread: 'repeat' })
        expect(kind).toBe('createRadialGradient')
        expect(geometry).toEqual([5, 5, 0, 5, 5, 32])
        expect(stops.at(0)?.[0]).toBe(0)
        expect(stops.at(-1)?.[0]).toBe(1)
    })

    test('a shrinking radial gradient never gets a negative radius', () => {
        const shape = {
            kind: 'radial',
            from: [0, 0, 4],
            to: [0, 0, 1],
        } as const
        expect(create({ shape, spread: 'reflect' }).geometry.at(-1)).toBe(0)
    })

    test('a partial sweep fills the rest of the turn with its end colors', () => {
        const { kind, geometry, stops } = create({
            shape: { kind: 'sweep', center: [3, 4], angles: [90, 270] },
        })
        expect(kind).toBe('createConicGradient')
        expect(geometry).toEqual([0, 3, 4])
        expect(stops).toEqual([
            [0, 'rgb(255,0,0)'],
            [0.25, 'rgb(255,0,0)'],
            [0.75, 'rgb(0,0,255)'],
            [1, 'rgb(0,0,255)'],
        ])
    })

    test('a sweep over more than a turn is cut between its stops', () => {
        const { stops } = create({
            shape: { kind: 'sweep', center: [0, 0], angles: [-180, 540] },
        })
        // The turn shows the middle half of the sweep.
        expect(stops).toEqual([
            [0, 'rgb(191.25,0,63.75)'],
            [1, 'rgb(63.75,0,191.25)'],
        ])
    })

    test('a backward sweep lists its stops in the order of the turn', () => {
        const { stops } = create({
            shape: { kind: 'sweep', center: [0, 0], angles: [360, 0] },
        })
        expect(stops.map(([offset]) => offset)).toEqual([0, 1])
        expect(stops.map(([, color]) => color)).toEqual([
            'rgb(0,0,255)',
            'rgb(255,0,0)',
        ])
    })

    test('a repeated sweep continues around the turn', () => {
        const { stops } = create({
            spread: 'repeat',
            shape: { kind: 'sweep', center: [0, 0], angles: [0, 90] },
        })
        expect(
            stops.filter(([, color]) => color === 'rgb(0,0,255)').length,
        ).toBeGreaterThanOrEqual(4)
        expect(stops.at(0)?.[0]).toBe(0)
        expect(stops.at(-1)?.[0]).toBe(1)
    })
})

describe('matrices', () => {
    test('the inverse undoes a matrix and a collapsed matrix has none', () => {
        const matrix: Matrix = [2, 1, -1, 3, 10, 20]
        const { a, b, c, d, e, f } = invert(matrix)!
        for (const [index, value] of multiply(matrix, [
            a,
            b,
            c,
            d,
            e,
            f,
        ]).entries())
            expect(value).toBeCloseTo([1, 0, 0, 1, 0, 0][index]!, 10)
        expect(invert([1, 2, 2, 4, 0, 0])).toBeUndefined()
        expect(invert([Infinity, 0, 0, 1, 0, 0])).toBeUndefined()
    })
})

function path(...box: number[]): FakePath {
    const made = new FakePath()
    made.rect(...box)
    return made
}

function boxShape(...box: [number, number, number, number]) {
    return {
        path: path(...box),
        source: new Uint8Array(),
        left: box[0],
        right: box[0] + box[2],
        top: box[1],
        bottom: box[1] + box[3],
    }
}

function fill(
    color: string | Gradient,
    ...box: [number, number, number, number]
): Op {
    return { op: 'fill', rule: 'nonzero', paint: color, ...boxShape(...box) }
}

const line: StrokeStyle = {
    width: 2,
    cap: 'round',
    join: 'bevel',
    miterLimit: 4,
    dash: [3, 1],
    dashOffset: 1,
}

/** Paints at two pixels per point; pages below 2.5 use twice of that. */
function paint(ops: readonly Op[], painter = new PagePainter()) {
    const page = canvas()
    page.width = 200
    page.height = 200
    painter.paint(page.getContext(), ops, 2)
    const [copy] = page.calls
    const strip = copy?.args[0]
    if (!(strip instanceof FakeCanvas)) throw new Error('nothing painted')
    return { page, strip, calls: strip.calls.slice(1) }
}

function shadow(changes: Partial<Shadow> = {}): Shadow {
    return {
        op: 'shadow',
        x: 0,
        y: 0,
        color: '#123',
        deviation: 2,
        rect: [-6, -6, 32, 22],
        cast: path(0, 0, 20, 10),
        key: 'a',
        ...boxShape(-6, -6, 32, 22),
        ...changes,
    }
}

/** The layers of shadows, in the order in which they are painted. */
function shadowLayers(...ops: Shadow[]): FakeCanvas[] {
    return paint(ops)
        .calls.filter(({ name }) => name === 'drawImage')
        .map(({ args }) => args[0] as FakeCanvas)
}

describe('painting a page', () => {
    test('starts with white paper and copies the result to the page', () => {
        const { page, strip } = paint([
            { op: 'rect', rect: [10, 20, 30, 40], color: '#123' },
        ])
        expect(strip.calls).toMatchObject([
            {
                name: 'fillRect',
                args: [0, 0, 400, 400],
                settings: { fillStyle: '#fff' },
            },
            {
                name: 'fillRect',
                args: [10, 20, 30, 40],
                transform: [4, 0, 0, 4, 0, 0],
                settings: { fillStyle: '#123' },
            },
        ])
        expect(page.calls).toHaveLength(1)
        expect(page.calls[0]?.args.slice(1)).toEqual([
            0, 0, 400, 400, 0, 0, 200, 200,
        ])
    })

    test('a repaint only touches the damaged rows', () => {
        const painter = new PagePainter()
        const page = canvas()
        page.width = 200
        page.height = 200
        const ops: Op[] = [
            { op: 'rect', rect: [0, 0, 50, 10], color: 'above' },
            { op: 'rect', rect: [0, 40, 50, 10], color: 'changed' },
        ]
        painter.paint(page.getContext(), ops, 2, { top: 40, bottom: 50 })
        const [copy] = page.calls
        const strip = copy!.args[0] as FakeCanvas
        expect(strip.calls.map(({ settings }) => settings.fillStyle)).toEqual([
            '#fff',
            'changed',
        ])
        // At the place that everything has on the whole page.
        expect(strip.calls).toMatchObject([
            { args: [0, 158, 400, 44] },
            { transform: [4, 0, 0, 4, 0, 0] },
        ])
        // One more row on each side, because shapes can share a pixel.
        expect(copy!.args.slice(-4)).toEqual([0, 79, 200, 22])

        page.calls.length = 0
        painter.paint(page.getContext(), ops, 2, { top: 500, bottom: 600 })
        expect(page.calls).toEqual([])
    })

    test('a transform applies until its end', () => {
        const { calls } = paint([
            { op: 'transform', matrix: [1, 0, 0, 1, 5, 6] },
            { op: 'rect', rect: [0, 0, 1, 1], color: 'inside' },
            { op: 'pop' },
            { op: 'rect', rect: [0, 0, 1, 1], color: 'outside' },
        ])
        expect(calls.map(({ transform }) => transform)).toEqual([
            [4, 0, 0, 4, 20, 24],
            [4, 0, 0, 4, 0, 0],
        ])
    })

    test('a clip is restored, also when the page ends inside of it', () => {
        const clip: Op = {
            op: 'clip',
            rule: 'evenodd',
            ...boxShape(0, 0, 10, 10),
        }
        const { calls } = paint([clip, fill('#000', 0, 0, 5, 5)])
        expect(calls.map(({ name }) => name)).toEqual([
            'save',
            'clip',
            'fill',
            'restore',
        ])
        expect(calls[1]?.args[1]).toBe('evenodd')
    })

    test('a layer is drawn apart and added with its opacity and blend mode', () => {
        const { calls } = paint([
            { op: 'layer', opacity: 0.5, blend: 'multiply' },
            fill('#0f0', 0, 0, 5, 5),
            { op: 'pop' },
            fill('#00f', 0, 0, 5, 5),
        ])
        expect(calls).toMatchObject([
            {
                name: 'drawImage',
                transform: [1, 0, 0, 1, 0, 0],
                settings: {
                    globalAlpha: 0.5,
                    globalCompositeOperation: 'multiply',
                },
            },
            {
                name: 'fill',
                settings: {
                    globalAlpha: 1,
                    globalCompositeOperation: 'source-over',
                },
            },
        ])
        const layer = calls[0]?.args[0] as FakeCanvas
        expect(layer.drawn).toEqual(['fill'])
    })

    test('a layer only has the rows of its content', () => {
        const { calls } = paint([
            { op: 'layer', opacity: 0.5, blend: 'source-over' },
            fill('#0f0', 0, 20, 5, 10),
            { op: 'layer', opacity: 0.4, blend: 'source-over' },
            fill('#00f', 0, 25, 5, 2),
            { op: 'pop' },
            { op: 'pop' },
            fill('#00f', 0, 0, 5, 5),
        ])
        const [outer, after] = calls
        const layer = outer?.args[0] as FakeCanvas
        // Four pixels per point, and one more row on each side.
        expect([layer.width, layer.height]).toEqual([400, 42])
        expect(outer?.args.slice(1)).toEqual([0, 79])
        expect(layer.calls).toMatchObject([
            { name: 'fill', transform: [4, 0, 0, 4, 0, -79] },
            { name: 'drawImage', settings: { globalAlpha: 0.4 } },
        ])
        const inner = layer.calls[1]?.args[0] as FakeCanvas
        expect([inner.width, inner.height]).toEqual([400, 10])
        expect(layer.calls[1]?.args.slice(1)).toEqual([0, 20])
        expect(inner.calls[0]?.transform).toEqual([4, 0, 0, 4, 0, -99])
        expect(after?.transform).toEqual([4, 0, 0, 4, 0, 0])
    })

    test('an empty layer draws nothing visible', () => {
        const { calls } = paint([
            { op: 'layer', opacity: 0.5, blend: 'source-over' },
            { op: 'pop' },
        ])
        const layer = calls[0]?.args[0] as FakeCanvas
        expect(layer.height).toBe(1)
        expect(layer.calls).toEqual([])
    })

    test('a mask keeps the content where the mask draws', () => {
        const { calls } = paint([
            { op: 'mask', ops: [fill('#fff', 0, 0, 2, 2)] },
            fill('#0f0', 0, 0, 5, 5),
            { op: 'pop' },
        ])
        const content = calls[0]?.args[0] as FakeCanvas
        expect(content.calls).toMatchObject([
            { name: 'fill', settings: { fillStyle: '#0f0' } },
            {
                name: 'drawImage',
                settings: { globalCompositeOperation: 'destination-in' },
            },
        ])
        const mask = content.calls[1]?.args[0] as FakeCanvas
        expect(mask.calls).toMatchObject([
            { name: 'fill', settings: { fillStyle: '#fff' } },
        ])
    })

    test('a shadow is blurred on a layer that casts it from outside', () => {
        const { calls } = paint([shadow({ x: 14, y: 24 })])
        expect(calls.map(({ name }) => name)).toEqual([
            'save',
            'clip',
            'drawImage',
            'restore',
        ])
        expect(calls[1]).toMatchObject({
            args: [{ calls: ['R-6 -6 32 22'] }, 'evenodd'],
            transform: [4, 0, 0, 4, 56, 96],
        })
        const [image, ...place] = calls[2]?.args ?? []
        expect(place).toEqual([-6, -6, 32, 22])
        const layer = image as FakeCanvas
        expect([layer.width, layer.height]).toEqual([128, 88])
        const [cast] = layer.calls
        // The box is left of the layer and its shadow is moved back.
        expect(cast).toMatchObject({
            name: 'fill',
            args: [{ calls: ['R0 0 20 10'] }, 'evenodd'],
            transform: [4, 0, 0, 4, -144, 24],
            settings: {
                shadowBlur: 16,
                shadowColor: '#123',
                shadowOffsetX: 168,
            },
        })
    })

    test('equal shadows are blurred once', () => {
        const [first, second, other] = shadowLayers(
            shadow(),
            shadow({ x: 50, path: path(0, 0, 5, 5) }),
            shadow({ key: 'b' }),
        )
        expect(second).toBe(first)
        expect(first?.calls).toHaveLength(1)
        expect(other).not.toBe(first)
    })

    test('a strong blur and a huge shadow have fewer pixels', () => {
        const widths = [
            [24, 100],
            [1, 14_400],
            [1, 100],
        ].map(
            ([deviation, side]) =>
                shadowLayers(shadow({ deviation, rect: [0, 0, side!, 10] }))[0]
                    ?.width,
        )
        // Half a pixel per point instead of four.
        expect(widths).toEqual([50, 4096, 400])
    })

    test('a gradient fills in its own coordinates', () => {
        const { calls } = paint([
            fill(
                gradient({ transform: [2, 0, 0, 2, 0, 0], opacity: 0.25 }),
                0,
                0,
                5,
                5,
            ),
            // Nothing is visible through a gradient without an area.
            fill(gradient({ transform: [0, 0, 0, 0, 0, 0] }), 0, 0, 5, 5),
        ])
        expect(calls).toMatchObject([
            {
                name: 'fill',
                transform: [8, 0, 0, 8, 0, 0],
                settings: {
                    globalAlpha: 0.25,
                    fillStyle: { kind: 'createLinearGradient' },
                },
            },
        ])
    })

    test('a gradient stroke covers the line it was stroked with', () => {
        function stroke(color: string | Gradient, style = line): Op {
            return {
                op: 'stroke',
                style,
                paint: color,
                ...boxShape(0, 0, 5, 5),
            }
        }
        const { calls } = paint([
            stroke('#abc'),
            stroke(gradient({ opacity: 0.5 })),
            stroke(gradient({ transform: [0, 0, 0, 0, 0, 0] })),
            stroke('#abc', { ...line, width: 0 }),
        ])
        expect(calls.map(({ name }) => name)).toEqual([
            'setLineDash',
            'stroke',
            'drawImage',
        ])
        expect(calls[0]?.args).toEqual([[3, 1]])
        expect(calls[1]?.settings).toMatchObject({
            strokeStyle: '#abc',
            lineWidth: 2,
            lineCap: 'round',
            lineJoin: 'bevel',
            miterLimit: 4,
            lineDashOffset: 1,
        })
        expect(calls[2]?.settings.globalAlpha).toBe(0.5)
        const layer = calls[2]?.args[0] as FakeCanvas
        expect(layer.calls.at(-1)).toMatchObject({
            name: 'fill',
            settings: {
                globalCompositeOperation: 'source-in',
                fillStyle: { kind: 'createLinearGradient' },
            },
        })
    })
})

describe('painting glyphs', () => {
    const face: Face = {
        key: 'face',
        unitsPerEm: 1000,
        ascent: 1,
        descent: 0,
        glyphs: new Map([
            [
                1,
                {
                    verbs: Uint8Array.of(0, 1, 4),
                    points: Float32Array.of(0, 0, 500, 0),
                    descent: 0,
                    ascent: 0,
                    path: undefined,
                },
            ],
            [
                2,
                {
                    verbs: new Uint8Array(),
                    points: new Float32Array(),
                    descent: 0,
                    ascent: 0,
                    path: undefined,
                },
            ],
        ]),
    }
    function run(changes: Partial<GlyphRun>): GlyphRun {
        return {
            op: 'glyphs',
            face,
            size: 10,
            baseline: 20,
            bold: 0,
            color: '#111',
            knockout: false,
            text: 'ab c',
            // A glyph, an empty one, one with a color bitmap and a glyph.
            ids: [1, 2, -1, 1],
            xs: [0, 5, 10, 15],
            ys: undefined,
            end: 20,
            area: undefined,
            left: -10,
            right: 30,
            top: 10,
            bottom: 22,
            ...changes,
        }
    }

    test('each outline is placed on the baseline', () => {
        const { calls } = paint([run({ ys: [0, 0, 0, 2] })])
        expect(calls.map(({ name }) => name)).toEqual(['fill', 'fill'])
        // 10 points with 1000 units per em at 4 pixels per point; y is up.
        const [first, last] = calls
        expect(first?.transform.slice(0, 4)).toEqual([0.04, 0, -0, -0.04])
        expect(first?.transform.slice(4)).toEqual([0, 80])
        expect(last?.transform.slice(4)).toEqual([60, 72])
    })

    test('a synthetic bold also strokes the outline', () => {
        const { calls } = paint([run({ bold: 0.5, ids: [1], xs: [0] })])
        expect(calls.map(({ name }) => name)).toEqual([
            'setLineDash',
            'fill',
            'stroke',
        ])
        expect(calls[2]?.settings).toMatchObject({
            strokeStyle: '#111',
            lineWidth: 50,
            lineJoin: 'round',
        })
    })

    test('glyphs of a translucent text are filled as one shape', () => {
        const { calls } = paint([run({ knockout: true })])
        expect(calls).toHaveLength(1)
        const [joined] = calls[0]!.args as [FakePath]
        expect(joined.calls).toEqual([
            'M0 0',
            'L500 0',
            'Z',
            'M0 0',
            'L500 0',
            'Z',
        ])
    })
})

describe('painting images', () => {
    const bitmap = { width: 100, height: 100, close: () => undefined }
    const picture: Picture = { kind: 'picture', bitmap, scale: Infinity }
    const rect = [10, 10, 20, 20] as const
    const drawing: Graphic = {
        kind: 'graphic',
        width: 10,
        height: 10,
        area: [0, 0, 10, 10],
        ops: [fill('#f0f', 0, 0, 5, 5)],
    }

    test('scaled pixels are kept for the next revision', () => {
        const painter = new PagePainter()
        const ops: Op[] = [{ op: 'resource', resource: picture, rect }]
        const { calls } = paint(ops, painter)
        expect(calls).toMatchObject([
            { name: 'drawImage', transform: [1, 0, 0, 1, 0, 0] },
        ])
        const [scaled, left, top] = calls[0]!.args as [
            FakeCanvas,
            number,
            number,
        ]
        expect([left, top]).toEqual([40, 40])
        expect([scaled.width, scaled.height]).toEqual([80, 80])
        expect(scaled.calls).toMatchObject([
            { name: 'drawImage', args: [bitmap, ...rect] },
        ])

        const repeated = paint(ops, painter)
        expect(repeated.calls.at(-1)?.args[0]).toBe(scaled)
        expect(scaled.calls).toHaveLength(1)

        painter.clear()
        expect(paint(ops, painter).calls[0]?.args[0]).not.toBe(scaled)
    })

    test('a rotated image is drawn directly', () => {
        const { calls } = paint([
            { op: 'transform', matrix: [0, 1, -1, 0, 50, 0] },
            { op: 'resource', resource: picture, rect },
            { op: 'pop' },
        ])
        expect(calls).toMatchObject([
            {
                name: 'drawImage',
                args: [bitmap, ...rect],
                transform: [0, 4, -4, 0, 200, 0],
            },
        ])
    })

    test('a drawing is scaled into its place and cut at its area', () => {
        const { calls } = paint([{ op: 'resource', resource: drawing, rect }])
        const scaled = calls[0]?.args[0] as FakeCanvas
        expect(scaled.calls.map(({ name }) => name)).toEqual([
            'save',
            'clip',
            'fill',
            'restore',
        ])
        // 10 units on 20 points at 4 pixels per point.
        expect(scaled.calls[2]?.transform.slice(0, 4)).toEqual([8, 0, 0, 8])
    })

    test('a repeated image is one pattern of whole pixels', () => {
        const painter = new PagePainter()
        const tiles: Op = {
            op: 'tiles',
            resource: picture,
            rect: [10, 10, 5.1, 5.1],
            cell: [10, 10, 5.1, 5.1],
            step: [5.1, 7.6],
            area: [12, 12, 40, 30],
        }
        const { calls } = paint([tiles], painter)
        expect(calls).toMatchObject([
            {
                name: 'fillRect',
                args: [12, 12, 40, 30],
                transform: [4, 0, 0, 4, 0, 0],
            },
        ])
        const { image, repetition, matrix } = calls[0]!.settings
            .fillStyle as FakePattern
        expect(repetition).toBe('repeat')
        // 20.4 × 30.4 pixels.
        expect([image.width, image.height]).toEqual([20, 30])
        expect(matrix).toEqual({
            a: 5.1 / 20,
            b: 0,
            c: 0,
            d: 7.6 / 30,
            e: 10,
            f: 10,
        })
        expect(image.calls).toMatchObject([
            {
                name: 'drawImage',
                args: [bitmap, 0, 0, 5.1, 5.1],
                transform: [20 / 5.1, 0, 0, 30 / 7.6, 0, 0],
            },
        ])

        const repeated = paint([tiles], painter).calls[0]
        expect((repeated?.settings.fillStyle as FakePattern).image).toBe(image)
    })

    test('a repeated image that covers its place is cut at the edges', () => {
        const { calls } = paint([
            {
                op: 'tiles',
                resource: picture,
                rect: [0, 10, 40, 20],
                cell: [10, 10, 20, 20],
                step: [25, 20],
                area: [10, 10, 100, 40],
            },
        ])
        const { image, matrix } = calls[0]!.settings.fillStyle as FakePattern
        expect(matrix).toMatchObject({ e: 10, f: 10 })
        expect(image.calls).toMatchObject([
            { name: 'save' },
            { name: 'clip', args: [{ calls: ['R0 0 20 20'] }] },
            { name: 'drawImage', args: [bitmap, -10, 0, 40, 20] },
            { name: 'restore' },
        ])
    })

    test.each([
        ['tiny', 0.01, 1],
        ['huge', 5000, 4096],
    ])(
        'a %s repeated image has a canvas with limits',
        (_name, side, pixels) => {
            const { calls } = paint([
                {
                    op: 'tiles',
                    resource: drawing,
                    rect: [0, 0, side, side],
                    cell: [0, 0, side, side],
                    step: [side, side],
                    area: [0, 0, 100, 100],
                },
            ])
            const { image } = calls[0]!.settings.fillStyle as FakePattern
            expect([image.width, image.height]).toEqual([pixels, pixels])
        },
    )

    test('images without an area or without pixels draw nothing', () => {
        const waiting = {
            kind: 'pdf',
            page: 0,
            file: new Uint8Array(),
            bitmap: undefined,
            scale: 0,
        } as const
        const { calls } = paint([
            { op: 'resource', resource: picture, rect: [10, 10, 0, 20] },
            { op: 'resource', resource: waiting, rect },
        ])
        expect(calls).toHaveLength(1)
        expect((calls[0]!.args[0] as FakeCanvas).calls).toEqual([])
    })
})
