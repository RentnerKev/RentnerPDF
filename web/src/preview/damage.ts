// Finds the part of a page that a revision changed, so that typing repaints a
// few lines instead of the whole page.
import { identity, multiply } from './matrix.ts'
import type {
    Band,
    Extent,
    Matrix,
    Op,
    RectTuple,
    Resource,
} from './Types/draw-list.types.ts'

function sameList<T>(
    a: ArrayLike<T> | undefined,
    b: ArrayLike<T> | undefined,
): boolean {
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

/** The extent of a drawing operation in its scope; scopes have none. */
function extentOf(op: Op): Extent | undefined {
    if (op.op === 'rect' || op.op === 'resource') {
        const [x, y, width, height] =
            op.op === 'rect' ? op.rect : resourceArea(op.resource, op.rect)
        return {
            left: Math.min(x, x + width),
            right: Math.max(x, x + width),
            top: Math.min(y, y + height),
            bottom: Math.max(y, y + height),
        }
    }
    return op.op === 'glyphs' || op.op === 'fill' || op.op === 'stroke'
        ? op
        : undefined
}

/**
 * Follows the open scopes and where they put their content on the page, which
 * is unknown for a mask.
 */
class Scopes {
    readonly #matrices: (Matrix | undefined)[] = []

    add(op: Op): void {
        const matrix = this.matrix
        if (op.op === 'pop') this.#matrices.pop()
        else if (op.op === 'clip' || op.op === 'layer')
            this.#matrices.push(matrix)
        else if (op.op === 'transform')
            this.#matrices.push(matrix && multiply(matrix, op.matrix))
        else if (op.op === 'mask') this.#matrices.push(undefined)
    }

    get matrix(): Matrix | undefined {
        return this.#matrices.length === 0 ? identity : this.#matrices.at(-1)
    }

    /** The rows of the page that something in the current scope covers. */
    rows(extent: Extent | undefined): Band | undefined {
        const matrix = this.matrix
        if (matrix === identity || extent === undefined) return extent
        if (matrix === undefined) return undefined
        const [, b, , d, , f] = matrix
        const { left, right, top, bottom } = extent
        const edges = [left, right].flatMap((x) => [
            b * x + d * top + f,
            b * x + d * bottom + f,
        ])
        return { top: Math.min(...edges), bottom: Math.max(...edges) }
    }
}

/**
 * `undefined` when both pages look the same, and `'all'` when a scope changes
 * or the rows of the change are unknown.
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
        const band = scopes.rows(extentOf(changed))
        if (band === undefined) return 'all'
        top = Math.min(top, band.top)
        bottom = Math.max(bottom, band.bottom)
    }
    return { top, bottom }
}

/**
 * The rows that show every shape in the band whole. Browsers antialias a shape
 * differently when the edge of the canvas or a clip cuts it. A box is no shape
 * unless it is turned.
 */
export function uncutBand(ops: readonly Op[], band: Band): Band {
    let { top, bottom } = band
    const scopes = new Scopes()
    for (const op of ops) {
        const [, b, c] = scopes.matrix ?? identity
        const isShape =
            b !== 0 ||
            c !== 0 ||
            op.op === 'glyphs' ||
            op.op === 'stroke' ||
            ((op.op === 'fill' || op.op === 'clip') && !op.isBox)
        const rows = scopes.rows(op.op === 'clip' ? op : extentOf(op))
        scopes.add(op)
        if (!isShape || rows === undefined) continue
        // An empty clip has no rows.
        if (rows.bottom >= band.top && rows.top <= band.bottom) {
            top = Math.min(top, rows.top)
            bottom = Math.max(bottom, rows.bottom)
        }
    }
    return { top, bottom }
}

/** Leaves out what is drawn entirely above or below the band. */
export function opsInBand(ops: readonly Op[], { top, bottom }: Band): Op[] {
    const scopes = new Scopes()
    return ops.filter((op) => {
        scopes.add(op)
        const band = scopes.rows(extentOf(op))
        return band === undefined || (band.bottom >= top && band.top <= bottom)
    })
}

const EVERYTHING: Band = { top: -Infinity, bottom: Infinity }
const NOTHING: Band = { top: Infinity, bottom: -Infinity }

/** The rows that each layer draws in, by the index of its operation. */
export function layerBands(ops: readonly Op[]): ReadonlyMap<number, Band> {
    const bands = new Map<number, Band>()
    const open: { op: Op['op']; index: number; band: Band }[] = []
    function add(band: Band): void {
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
        const band = extentOf(op)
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
