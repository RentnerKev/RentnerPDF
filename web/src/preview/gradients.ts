// Canvas gradients end with their last color. Reflected and repeated ones are
// drawn as one long gradient that holds several periods.
import { cssColor } from './reader.ts'
import type { CanvasGradient, Context } from './Types/canvas.types.ts'
import type { Gradient, GradientStop, Rgba } from './Types/draw-list.types.ts'

/** How often a linear gradient continues to each side. */
const PERIODS = 16

/** The stops of `periods` periods; the first one starts at `first`. */
function repeatStops(
    { spread, stops }: Gradient,
    first: number,
    periods: number,
): GradientStop[] {
    return Array.from({ length: periods }, (_, index) => {
        const period = first + index
        const reversed = spread === 'reflect' && period % 2 !== 0
        return (reversed ? stops.toReversed() : stops).map((stop) => ({
            offset: period + (reversed ? 1 - stop.offset : stop.offset),
            color: stop.color,
        }))
    }).flat()
}

function mix(a: Rgba, b: Rgba, share: number): Rgba {
    function channel(index: 0 | 1 | 2 | 3) {
        return a[index] + (b[index] - a[index]) * share
    }
    return [channel(0), channel(1), channel(2), channel(3)]
}

/** The color of sorted stops at `offset`; outside of them the nearest one. */
function colorAt(stops: readonly GradientStop[], offset: number): Rgba {
    const next = stops.findIndex((stop) => stop.offset > offset)
    const after = stops[next === -1 ? stops.length - 1 : next]
    const before = stops[next === -1 ? stops.length - 1 : next - 1] ?? after
    if (after === undefined || before === undefined) return [0, 0, 0, 0]
    const span = after.offset - before.offset
    return span === 0
        ? after.color
        : mix(before.color, after.color, (offset - before.offset) / span)
}

function addStops(
    target: CanvasGradient,
    stops: readonly GradientStop[],
    position: (offset: number) => number,
): CanvasGradient {
    for (const { offset, color } of stops) {
        const place = Math.min(1, Math.max(0, position(offset)))
        target.addColorStop(place, cssColor(color))
    }
    return target
}

export function createGradient(
    context: Context,
    gradient: Gradient,
): CanvasGradient {
    const { shape, spread, stops } = gradient
    const isPad = spread === 'pad'
    if (shape.kind === 'linear') {
        const [x1, y1, x2, y2] = shape.line
        const first = isPad ? 0 : -PERIODS
        const periods = isPad ? 1 : 2 * PERIODS
        function x(t: number) {
            return x1 + t * (x2 - x1)
        }
        function y(t: number) {
            return y1 + t * (y2 - y1)
        }
        return addStops(
            context.createLinearGradient(
                x(first),
                y(first),
                x(first + periods),
                y(first + periods),
            ),
            isPad ? stops : repeatStops(gradient, first, periods),
            (offset) => (offset - first) / periods,
        )
    }
    if (shape.kind === 'radial') {
        const { from, to } = shape
        const periods = isPad ? 1 : PERIODS
        function at(axis: 0 | 1 | 2) {
            return from[axis] + periods * (to[axis] - from[axis])
        }
        return addStops(
            context.createRadialGradient(
                ...from,
                at(0),
                at(1),
                Math.max(0, at(2)),
            ),
            isPad ? stops : repeatStops(gradient, 0, periods),
            (offset) => offset / periods,
        )
    }
    // A conic gradient goes around once from its angle; the colors of a
    // shorter or longer sweep are placed on that turn.
    const [start, end] = shape.angles
    const sweep = end - start
    function turn(offset: number) {
        return (start + offset * sweep) / 360
    }
    const offsets = [0, 1].map((turns) =>
        sweep === 0 ? 0 : (turns * 360 - start) / sweep,
    )
    const low = Math.min(...offsets)
    const high = Math.max(...offsets)
    const all = isPad
        ? stops
        : repeatStops(
              gradient,
              Math.floor(low),
              Math.ceil(high) - Math.floor(low),
          )
    const visible = [
        { offset: low, color: colorAt(all, low) },
        ...all.filter(({ offset }) => offset > low && offset < high),
        { offset: high, color: colorAt(all, high) },
    ]
    return addStops(
        context.createConicGradient(0, ...shape.center),
        sweep < 0 ? visible.toReversed() : visible,
        turn,
    )
}
