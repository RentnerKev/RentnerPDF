// Which rows of a page the live preview repaints after a change.
import { describe, expect, test } from 'bun:test'
import {
    findDamage,
    layerBands,
    opsInBand,
    uncutBand,
} from '../../preview/damage.ts'
import type {
    Band,
    Face,
    GlyphRun,
    Graphic,
    Op,
    StrokeStyle,
} from '../../preview/Types/draw-list.types.ts'

const face: Face = {
    key: 'face',
    unitsPerEm: 1000,
    ascent: 800,
    descent: -200,
    glyphs: new Map(),
}
const style: StrokeStyle = {
    width: 1,
    cap: 'butt',
    join: 'miter',
    miterLimit: 4,
    dash: [],
    dashOffset: 0,
}

type Turn = readonly [a: number, b: number, c: number, d: number]
/** A quarter to the right. */
const quarter: Turn = [0, 1, -1, 0]

/** A line of text between two rows. */
function text(
    top: number,
    changes: Partial<GlyphRun> & { readonly text?: string } = {},
): GlyphRun {
    return {
        op: 'glyphs',
        face,
        size: 10,
        baseline: top + 8,
        bold: 0,
        color: '#000',
        knockout: false,
        text: 'Text',
        ids: [1, 2],
        xs: [0, 6],
        ys: undefined,
        end: 12,
        area: undefined,
        left: -10,
        right: 22,
        top,
        bottom: top + 10,
        ...changes,
    }
}
function rect(top: number, height: number, color = '#fff'): Op {
    return {
        op: 'rect',
        rect: [0, top, 100, height],
        color,
    }
}
/** A path operation; its source bytes stand for its whole description. */
function shape(top: number, bottom: number, source: number, isBox = false) {
    return {
        path: undefined as never,
        isBox,
        source: new Uint8Array([source]),
        left: 0,
        right: 100,
        top,
        bottom,
    }
}
function fill(...args: Parameters<typeof shape>): Op {
    return {
        op: 'fill',
        rule: 'nonzero',
        paint: '#000',
        ...shape(...args),
    }
}
function stroke(...args: Parameters<typeof shape>): Op {
    return {
        op: 'stroke',
        style,
        paint: '#000',
        ...shape(...args),
    }
}
function clip(...args: Parameters<typeof shape>): Op {
    return {
        op: 'clip',
        rule: 'nonzero',
        ...shape(...args),
    }
}
function layer(opacity: number): Op {
    return {
        op: 'layer',
        opacity,
        blend: 'normal',
    }
}
function transform(x: number, turn: Turn = [1, 0, 0, 1]): Op {
    return {
        op: 'transform',
        matrix: [...turn, x, 0],
    }
}
const pop: Op = { op: 'pop' }
const graphic: Graphic = {
    kind: 'graphic',
    width: 10,
    height: 10,
    // The drawing reaches above and below its box.
    area: [0, -5, 10, 20],
    ops: [],
}
function picture(top: number, resource = graphic): Op {
    return {
        op: 'resource',
        resource,
        rect: [0, top, 20, 20],
    }
}

function everyOperation(): Op[] {
    return [
        rect(0, 10),
        clip(0, 100, 1),
        text(20, { ids: [1, 2], ys: [0, 1] }),
        fill(0, 5, 2),
        stroke(5, 9, 3),
        pop,
        transform(4),
        layer(0.5),
        picture(40),
        pop,
        pop,
    ]
}
function between(op: Op): Op[] {
    return [rect(0, 500), op, text(400)]
}
function layered(op: Op): Op[] {
    return [layer(0.5), rect(0, 90), op, pop]
}
function transformed(turn: Turn, ...ops: Op[]): Op[] {
    return [transform(0, turn), ...ops, pop]
}
function clipped(op: Op): Op[] {
    return [clip(0, 100, 1), op, pop]
}
function afterLayer(op: Op): Op[] {
    return [layer(0.5), text(0), pop, op]
}

describe('findDamage', () => {
    test('a new page is all damage and the same content is none', () => {
        const page = [rect(0, 10), text(20)]
        expect(findDamage(undefined, page)).toBe('all')
        expect(findDamage(page, page)).toBeUndefined()
    })

    test('a page read again from another draw list looks the same', () => {
        expect(findDamage(everyOperation(), everyOperation())).toBeUndefined()
    })

    test.each<[name: string, before: Op, after: Op, band: Band]>([
        [
            'a longer text',
            text(20),
            text(20, { ids: [1, 2, 3], xs: [0, 6, 12], text: 'Texts' }),
            { top: 20, bottom: 30 },
        ],
        [
            'another color',
            text(20),
            text(20, { color: '#f00' }),
            { top: 20, bottom: 30 },
        ],
        [
            'glyphs at other places',
            text(20),
            text(20, { xs: [0, 7] }),
            { top: 20, bottom: 30 },
        ],
        ['a text that moved down', text(20), text(35), { top: 20, bottom: 45 }],
        ['a taller box', rect(10, 5), rect(10, 25), { top: 10, bottom: 35 }],
        [
            'a box with a negative height',
            rect(30, -10),
            rect(30, -10, '#000'),
            { top: 20, bottom: 30 },
        ],
        ['another path', fill(5, 9, 1), fill(6, 12, 2), { top: 5, bottom: 12 }],
        [
            'a line in place of an area',
            fill(5, 9, 1),
            stroke(5, 9, 1),
            { top: 5, bottom: 9 },
        ],
        [
            // Its box of 10 points is drawn 20 points high.
            'a drawing that reaches out of its box',
            picture(40, { ...graphic }),
            picture(40),
            { top: 30, bottom: 70 },
        ],
    ])('%s damages only its own rows', (_name, before, after, band) => {
        expect(findDamage(between(before), between(after))).toEqual(band)
    })

    test('added and removed lines damage the rows between them', () => {
        const lines = [text(0), text(10), text(20)]
        expect(findDamage(lines, lines.toSpliced(1, 1))).toEqual({
            top: 10,
            bottom: 20,
        })
        expect(findDamage(lines, [...lines, text(30)])).toEqual({
            top: 30,
            bottom: 40,
        })
    })

    test('changes inside of a clip keep their rows', () => {
        expect(
            findDamage(clipped(text(20)), clipped(text(20, { size: 11 }))),
        ).toEqual({ top: 20, bottom: 30 })
    })

    test.each<[name: string, before: Op[], after: Op[]]>([
        ['of a transform', [transform(1), text(0)], [transform(2), text(0)]],
        ['of an opacity', [layer(0.5), text(0)], [layer(0.6), text(0)]],
        [
            // Masks are never compared.
            'of a mask',
            [{ op: 'mask', ops: [] }, text(0)],
            [{ op: 'mask', ops: [] }, text(0)],
        ],
    ])('a change %s repaints the page', (_name, before, after) => {
        expect(findDamage([...before, pop], [...after, pop])).toBe('all')
    })

    test('a change inside a transform damages the rows it is moved to', () => {
        for (const [turn, band] of [
            [[1, 0, 0, 1], { top: 20, bottom: 40 }],
            [[-2, 0, 0, 2], { top: 40, bottom: 80 }],
            // The rows are where the text starts and ends.
            [quarter, { top: -10, bottom: 22 }],
        ] as const)
            expect(
                findDamage(
                    transformed(turn, text(20)),
                    transformed(turn, text(30)),
                ),
            ).toEqual(band)
    })

    test('nested transforms apply from the inside out', () => {
        const [before, after] = ['#000', '#111'].map((color) =>
            transformed(
                [1, 0, 0, 3],
                ...transformed(quarter, ...clipped(rect(5, 10, color))),
            ),
        )
        expect(findDamage(before, after!)).toEqual({ top: 0, bottom: 300 })
    })

    test('a change inside a layer keeps its rows', () => {
        expect(findDamage(layered(text(20)), layered(text(22)))).toEqual({
            top: 20,
            bottom: 32,
        })
    })

    test('a change after a closed layer keeps its rows', () => {
        expect(findDamage(afterLayer(text(20)), afterLayer(text(22)))).toEqual({
            top: 20,
            bottom: 32,
        })
    })
})

describe('uncutBand', () => {
    const band = { top: 20, bottom: 30 }

    test('grows over shapes that the band would cut', () => {
        const ops = [text(15), stroke(28, 44, 1), clip(12, 22, 2)]
        expect(uncutBand(ops, band)).toEqual({ top: 12, bottom: 44 })
    })

    test('boxes can be cut and shapes outside stay outside', () => {
        const ops = [
            rect(0, 100),
            fill(0, 100, 1, true),
            text(0),
            text(40),
            layer(1),
            pop,
        ]
        expect(uncutBand(ops, band)).toEqual(band)
    })

    test('grows over what a transform moves into the band', () => {
        const box = fill(0, 10, 1, true)
        const large: Turn = [4, 0, 0, 4]
        for (const [ops, expected] of [
            // Turned boxes have slanted edges.
            [transformed(quarter, box), { top: 0, bottom: 100 }],
            [transformed(quarter, rect(0, 10)), { top: 0, bottom: 100 }],
            [transformed(large, box, rect(0, 10)), band],
            [transformed(large, text(5)), { top: 20, bottom: 60 }],
            [transformed(large, text(20)), band],
        ] as const)
            expect(uncutBand([...ops, rect(0, 90)], band)).toEqual(expected)
    })

    test('an empty clip in a transform has no rows', () => {
        const nothing = {
            ...clip(Infinity, -Infinity, 1),
            left: Infinity,
            right: -Infinity,
        } as Op
        const ops = [transform(0, quarter), nothing, pop, pop]
        expect(uncutBand(ops, band)).toEqual(band)
    })
})

describe('opsInBand', () => {
    test('leaves out what is above or below', () => {
        const inside = [rect(0, 100), text(15), picture(40)]
        const ops = [...inside, text(0), rect(80, 5), picture(60)]
        expect(opsInBand(ops, { top: 20, bottom: 35 })).toEqual(inside)
    })

    test('keeps scopes and what a transform moves into the band', () => {
        const scopes = [clip(0, 5, 1), pop, transform(0, [6, 0, 0, 6]), pop]
        const [open, close, enlarge, end] = scopes as [Op, Op, Op, Op]
        const ops = [open, text(0), close, enlarge, text(0), text(20), end]
        expect(opsInBand(ops, { top: 50, bottom: 60 })).toEqual([
            open,
            close,
            enlarge,
            text(0),
            end,
        ])
    })

    test('keeps the content of a mask', () => {
        const ops: Op[] = [{ op: 'mask', ops: [] }, text(0), pop]
        expect(opsInBand(ops, { top: 50, bottom: 60 })).toEqual(ops)
    })
})

describe('layerBands', () => {
    test('a layer covers its content and the layers inside of it', () => {
        const ops = [
            rect(0, 200),
            layer(0.5),
            clip(0, 100, 1),
            text(20),
            layer(0.5),
            rect(50, 5),
            pop,
            pop,
            pop,
            text(400),
        ]
        expect([...layerBands(ops)]).toEqual([
            [4, { top: 50, bottom: 55 }],
            [1, { top: 20, bottom: 55 }],
        ])
    })

    test('content that a transform or a mask moves can be anywhere', () => {
        const everywhere = { top: -Infinity, bottom: Infinity }
        for (const scope of [transform(4), { op: 'mask', ops: [] } as const]) {
            const ops = [layer(0.5), scope, text(0), pop, pop]
            expect([...layerBands(ops)]).toEqual([[0, everywhere]])
        }
    })
})
