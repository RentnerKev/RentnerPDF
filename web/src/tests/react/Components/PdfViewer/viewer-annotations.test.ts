import { expect, test } from 'bun:test'
import {
    markMatch,
    markSelection,
    placeComment,
    sortAnnotations,
    type ScreenRect,
} from '../../../../react/Components/PdfViewer/viewer-annotations.ts'
import type { PdfTextRun } from '../../../../viewer/core.ts'

function run(
    text: string,
    x: number,
    y: number,
    width: number,
    angle?: number,
): PdfTextRun {
    return { text, x, y, width, height: 10, ...(angle && { angle }) }
}

function rect(
    left: number,
    top: number,
    right: number,
    bottom: number,
): ScreenRect {
    return { left, top, right, bottom }
}

function whole(index: number, text: string, area: ScreenRect) {
    return {
        index,
        text,
        part: area,
        whole: area,
    }
}

function comment(id: number, pageIndex: number, y: number) {
    return {
        id,
        annotation: { type: 'comment' as const, pageIndex, x: 0, y, text: '' },
    }
}

test('a selection gives one box per line, from its first to its last letter', () => {
    const runs = [
        run('Pay within', 10, 20, 100),
        run('30 days', 115, 20, 70),
        run('of receipt', 10, 35, 100),
    ]
    const mark = markSelection(
        runs,
        [
            {
                index: 0,
                text: 'within',
                part: rect(80, 40, 220, 60),
                whole: rect(20, 40, 220, 60),
            },
            whole(1, '30 days', rect(230, 40, 370, 60)),
            {
                index: 2,
                text: 'of',
                part: rect(20, 70, 60, 90),
                whole: rect(20, 70, 220, 90),
            },
        ],
        0,
    )
    expect(mark).toEqual({
        text: 'within 30 days of',
        boxes: [
            { x: 40, y: 20, width: 145, height: 10 },
            { x: 10, y: 35, width: 20, height: 10 },
        ],
    })
})

test('a selection has the same box however the viewer turns the page', () => {
    const runs = [run('abcd', 10, 20, 40)]
    const expected = { x: 10, y: 20, width: 10, height: 10 }
    const all = rect(100, 100, 140, 140)
    // The first quarter of the run, where the turned page shows it.
    const parts = [
        rect(100, 100, 110, 140),
        rect(100, 100, 140, 110),
        rect(130, 100, 140, 140),
        rect(100, 130, 140, 140),
    ]
    for (const [turn, part] of parts.entries())
        expect(
            markSelection(
                runs,
                [{ index: 0, text: 'a', part, whole: all }],
                turn * 90,
            ).boxes,
        ).toEqual([expected])
    // Text that already stands on its side needs one turn less.
    const [box] = markSelection(
        [run('abcd', 10, 20, 40, 90)],
        [
            {
                index: 0,
                text: 'b',
                part: rect(100, 110, 140, 120),
                whole: all,
            },
        ],
        0,
    ).boxes
    expect(box!.x).toBeCloseTo(10)
    expect(box).toMatchObject({ y: 30, width: 10, height: 10, angle: 90 })
})

test('a selection without letters marks nothing', () => {
    const area = rect(0, 0, 10, 10)
    expect(
        markSelection(
            [run(' ', 0, 0, 5)],
            [
                whole(0, ' ', area),
                whole(4, 'gone', area),
                { ...whole(0, 'a', area), part: rect(3, 0, 3, 10) },
            ],
            0,
        ),
    ).toEqual({ boxes: [], text: '' })
})

test('columns stay apart, and runs of one line grow together', () => {
    const area = rect(0, 0, 10, 10)
    const mark = markSelection(
        [
            run('Total', 10, 20, 30),
            { ...run('EUR', 42, 18, 20), height: 14 },
            run('12.50', 200, 20, 30),
        ],
        [
            whole(0, 'Total', area),
            whole(1, 'EUR', area),
            whole(2, '12.50', area),
        ],
        0,
    )
    expect(mark.boxes).toEqual([
        { x: 10, y: 18, width: 52, height: 14 },
        { x: 200, y: 20, width: 30, height: 10 },
    ])
})

test('a search match has boxes from its first to its last letter', () => {
    const match = {
        page: 0,
        firstRun: 0,
        lastRun: 1,
        start: 4,
        end: 2,
        x: 0,
        y: 0,
    }
    expect(
        markMatch([run('Pay by', 0, 0, 60), run('Friday', 0, 12, 60)], match),
    ).toEqual({
        text: 'by Fr',
        boxes: [
            { x: 40, y: 0, width: 20, height: 10 },
            { x: 0, y: 12, width: 20, height: 10 },
        ],
    })
    // The first letters of a word from right to left are on its right.
    expect(
        markMatch([run('שלום', 0, 0, 40)], {
            ...match,
            lastRun: 0,
            start: 0,
            end: 1,
        }).boxes,
    ).toEqual([{ x: 30, y: 0, width: 10, height: 10 }])
    expect(markMatch([], match).boxes).toEqual([])
})

test('comments stay on their page and follow its order', () => {
    const size = { width: 200, height: 100 }
    expect(placeComment(-5, 40, size)).toEqual({ x: 0, y: 40 })
    expect(placeComment(195, 99, size)).toEqual({ x: 180, y: 80 })
    const highlight = {
        id: 4,
        annotation: {
            type: 'highlight' as const,
            pageIndex: 0,
            boxes: [run('', 0, 15, 5)],
        },
    }
    expect(
        sortAnnotations([
            comment(1, 1, 5),
            comment(2, 0, 30),
            comment(3, 0, 10),
            highlight,
        ]).map(({ id }) => id),
    ).toEqual([3, 4, 2, 1])
})
