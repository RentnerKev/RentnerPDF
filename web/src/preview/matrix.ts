import type { MatrixInit } from './Types/canvas.types.ts'
import type { Matrix } from './Types/draw-list.types.ts'

export const identity: Matrix = [1, 0, 0, 1, 0, 0]

/** Applies `n` first, then `m`. */
export function multiply(m: Matrix, n: Matrix): Matrix {
    return [
        m[0] * n[0] + m[2] * n[1],
        m[1] * n[0] + m[3] * n[1],
        m[0] * n[2] + m[2] * n[3],
        m[1] * n[2] + m[3] * n[3],
        m[0] * n[4] + m[2] * n[5] + m[4],
        m[1] * n[4] + m[3] * n[5] + m[5],
    ]
}

/** `undefined` for a matrix that collapses everything. */
export function invert([a, b, c, d, e, f]: Matrix): MatrixInit | undefined {
    const determinant = a * d - b * c
    if (determinant === 0 || !Number.isFinite(determinant)) return undefined
    return {
        a: d / determinant,
        b: -b / determinant,
        c: -c / determinant,
        d: a / determinant,
        e: (c * f - d * e) / determinant,
        f: (b * e - a * f) / determinant,
    }
}
