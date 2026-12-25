// Finds the part of a page that a revision changed, so that typing repaints a
// few lines instead of the whole page.
import type { Band, Op, RectTuple, Resource } from './Types/draw-list.types.ts'

const sameList = <T>(
    a: ArrayLike<T> | undefined,
    b: ArrayLike<T> | undefined,
): boolean => {
    if (a === b) return true
    if (a?.length !== b?.length || a === undefined || b === undefined)
        return false
    for (let index = 0; index < a.length; index++) {
        if (a[index] !== b[index]) return false
    }
    return true
}

function sameOp(a: Op, b: Op): boolean {
    if (a === b) return true
    switch (a.op) {
        case 'glyphs':
            return (
                b.op === 'glyphs' &&
                a.text === b.text &&
                a.face === b.face &&
                a.size === b.size &&
                a.baseline === b.baseline &&
                a.color === b.color &&
                a.bold === b.bold &&
                a.knockout === b.knockout &&
                sameList(a.ids, b.ids) &&
                sameList(a.xs, b.xs) &&
                sameList(a.ys, b.ys)
            )
        case 'rect':
            return (
                b.op === 'rect' &&
                a.color === b.color &&
                sameList(a.rect, b.rect)
            )
        case 'fill':
        case 'stroke':
        case 'clip':
            return b.op === a.op && sameList(a.source, b.source)
        case 'resource':
            return (
                b.op === 'resource' &&
                a.resource === b.resource &&
                sameList(a.rect, b.rect)
            )
        case 'transform':
            return b.op === 'transform' && sameList(a.matrix, b.matrix)
        case 'layer':
            return (
                b.op === 'layer' &&
                a.opacity === b.opacity &&
                a.blend === b.blend
            )
        case 'mask':
            return false
        case 'pop':
            return b.op === 'pop'
    }
}

/** Where a resource at `rect` may draw. */
export function resourceArea(
    resource: Resource,
    [x, y, width, height]: RectTuple,
): RectTuple {
    if (resource.kind !== 'graphic') return [x, y, width, height]
    const [left, top, columns, rows] = resource.area
    const scaleX = width / resource.width
    const scaleY = height / resource.height
    return [
        x + left * scaleX,
        y + top * scaleY,
        columns * scaleX,
        rows * scaleY,
    ]
}

/** The extent of a drawing operation; scopes have none. */
function bandOf(op: Op): Band | undefined {
    if (op.op === 'rect' || op.op === 'resource') {
        const [, y, , height] =
            op.op === 'rect' ? op.rect : resourceArea(op.resource, op.rect)
        return { top: Math.min(y, y + height), bottom: Math.max(y, y + height) }
    }
    return op.op === 'glyphs' || op.op === 'fill' || op.op === 'stroke'
        ? op
        : undefined
}

/**
 * Follows the open scopes. Content of a transform or mask has no extent of its
 * own on the page. A layer blends its content where it is.
 */
class Scopes {
    readonly #moves: boolean[] = []

    add(op: Op): void {
        if (op.op === 'pop') this.#moves.pop()
        else if (op.op === 'clip' || op.op === 'layer') this.#moves.push(false)
        else if (op.op === 'transform' || op.op === 'mask')
            this.#moves.push(true)
    }

    get movesContent(): boolean {
        return this.#moves.includes(true)
    }
}

/**
 * `undefined` when both pages look the same, and `'all'` when the change is in
 * a scope that moves its content.
 */
export function findDamage(
    before: readonly Op[] | undefined,
    after: readonly Op[],
): Band | 'all' | undefined {
    if (before === undefined) return 'all'
    if (before === after) return undefined
    const shared = Math.min(before.length, after.length)
    let start = 0
    const scopes = new Scopes()
    while (start < shared) {
        const op = after[start] as Op
        if (!sameOp(before[start] as Op, op)) break
        scopes.add(op)
        start++
    }
    if (start === before.length && start === after.length) return undefined
    if (scopes.movesContent) return 'all'
    let end = 0
    while (
        end < shared - start &&
        sameOp(before.at(-1 - end) as Op, after.at(-1 - end) as Op)
    )
        end++
    let top = Infinity
    let bottom = -Infinity
    for (const changed of [
        ...before.slice(start, before.length - end),
        ...after.slice(start, after.length - end),
    ]) {
        const band = bandOf(changed)
        if (band === undefined) return 'all'
        top = Math.min(top, band.top)
        bottom = Math.max(bottom, band.bottom)
    }
    return { top, bottom }
}

/**
 * The rows that show every shape in the band whole. Browsers antialias a shape
 * differently when the edge of the canvas or a clip cuts it.
 */
export function uncutBand(ops: readonly Op[], band: Band): Band {
    let { top, bottom } = band
    for (const op of ops) {
        const isShape =
            op.op === 'glyphs' ||
            op.op === 'stroke' ||
            ((op.op === 'fill' || op.op === 'clip') && !op.isBox)
        const extent = op.op === 'clip' ? op : bandOf(op)
        if (!isShape || extent === undefined) continue
        if (extent.bottom < band.top || extent.top > band.bottom) continue
        top = Math.min(top, extent.top)
        bottom = Math.max(bottom, extent.bottom)
    }
    return { top, bottom }
}

/** Leaves out what is drawn entirely above or below the band. */
export function opsInBand(ops: readonly Op[], { top, bottom }: Band): Op[] {
    const scopes = new Scopes()
    return ops.filter((op) => {
        scopes.add(op)
        const band = scopes.movesContent ? undefined : bandOf(op)
        return band === undefined || (band.bottom >= top && band.top <= bottom)
    })
}

const EVERYTHING: Band = { top: -Infinity, bottom: Infinity }
const NOTHING: Band = { top: Infinity, bottom: -Infinity }

/** The rows that each layer draws in, by the index of its operation. */
export function layerBands(ops: readonly Op[]): ReadonlyMap<number, Band> {
    const bands = new Map<number, Band>()
    const open: { op: Op['op']; index: number; band: Band }[] = []
    const add = (band: Band): void => {
        const scope = open.at(-1)
        if (scope !== undefined)
            scope.band = {
                top: Math.min(scope.band.top, band.top),
                bottom: Math.max(scope.band.bottom, band.bottom),
            }
    }
    for (const [index, op] of ops.entries()) {
        if (op.op === 'pop') {
            const scope = open.pop()
            if (scope === undefined) continue
            if (scope.op === 'layer') bands.set(scope.index, scope.band)
            add(scope.band)
            continue
        }
        const band = bandOf(op)
        if (band !== undefined) add(band)
        else {
            const isKnown = op.op === 'clip' || op.op === 'layer'
            open.push({
                op: op.op,
                index,
                band: isKnown ? NOTHING : EVERYTHING,
            })
        }
    }
    return bands
}
