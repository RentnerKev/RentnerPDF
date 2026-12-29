// The modules of a QR code: the fixed patterns, the codewords between them
// and the mask that a reader can tell apart best (ISO/IEC 18004, 6.3, 7.7 to
// 7.10).
import type { QrErrorCorrection, QrModules } from './Types/qr.types.ts'

const FORMAT_BITS: Record<QrErrorCorrection, number> = {
    L: 1,
    M: 0,
    Q: 3,
    H: 2,
}

type Mask = (x: number, y: number) => boolean

const MASKS: readonly Mask[] = [
    (x, y) => (x + y) % 2 === 0,
    (_x, y) => y % 2 === 0,
    (x) => x % 3 === 0,
    (x, y) => (x + y) % 3 === 0,
    (x, y) => (Math.floor(x / 3) + Math.floor(y / 2)) % 2 === 0,
    (x, y) => ((x * y) % 2) + ((x * y) % 3) === 0,
    (x, y) => (((x * y) % 2) + ((x * y) % 3)) % 2 === 0,
    (x, y) => (((x + y) % 2) + ((x * y) % 3)) % 2 === 0,
]

/** Modules while they are drawn: `fixed` ones hold no data and no mask. */
class Grid implements QrModules {
    readonly dark: Uint8Array
    readonly fixed: Uint8Array

    constructor(readonly size: number) {
        this.dark = new Uint8Array(size * size)
        this.fixed = new Uint8Array(size * size)
    }

    /** Sets a module of a fixed pattern; one outside the code does not count. */
    fix(x: number, y: number, dark: boolean | number): void {
        if (x < 0 || y < 0 || x >= this.size || y >= this.size) return
        this.dark[y * this.size + x] = Number(dark)
        this.fixed[y * this.size + x] = 1
    }

    /** Rings around a center, dark except those at the distances `light`. */
    rings(x: number, y: number, radius: number, light: string): void {
        for (let dy = -radius; dy <= radius; dy++) {
            for (let dx = -radius; dx <= radius; dx++) {
                const distance = Math.max(Math.abs(dx), Math.abs(dy))
                this.fix(x + dx, y + dy, !light.includes(String(distance)))
            }
        }
    }
}

/** The centers of the alignment patterns on both axes. */
function alignment(version: number): number[] {
    if (version === 1) return []
    const count = Math.floor(version / 7) + 2
    const step =
        version === 32 ? 26 : Math.ceil((version * 4 + 4) / (count * 2 - 2)) * 2
    const last = version * 4 + 10
    return Array.from({ length: count }, (_, index) =>
        index === 0 ? 6 : last - (count - 1 - index) * step,
    )
}

/** `value` followed by the remainder of its division by a BCH polynomial. */
function withRemainder(value: number, polynomial: number): number {
    const degree = 31 - Math.clz32(polynomial)
    let remainder = value
    for (let step = 0; step < degree; step++) {
        const isDivisible = (remainder >>> (degree - 1)) & 1
        remainder = (remainder << 1) ^ (isDivisible * polynomial)
    }
    return (value << degree) | remainder
}

/** The level and the mask, twice, and the one module that is always dark. */
function drawFormat(grid: Grid, level: QrErrorCorrection, mask: number): void {
    const { size } = grid
    const bits = withRemainder((FORMAT_BITS[level] << 3) | mask, 0x537) ^ 0x5412
    for (let index = 0; index < 15; index++) {
        const bit = (bits >>> index) & 1
        // Down and to the left around the first finder, past the timing.
        if (index < 8) grid.fix(8, index < 6 ? index : index + 1, bit)
        else grid.fix(index === 8 ? 7 : 14 - index, 8, bit)
        if (index < 8) grid.fix(size - 1 - index, 8, bit)
        else grid.fix(8, size - 15 + index, bit)
    }
    grid.fix(8, size - 8, true)
}

function drawVersion(grid: Grid, version: number): void {
    if (version < 7) return
    const bits = withRemainder(version, 0x1f25)
    for (let index = 0; index < 18; index++) {
        const bit = (bits >>> index) & 1
        const across = grid.size - 11 + (index % 3)
        const along = Math.floor(index / 3)
        grid.fix(across, along, bit)
        grid.fix(along, across, bit)
    }
}

function drawPatterns(grid: Grid, version: number): void {
    const { size } = grid
    for (let index = 0; index < size; index++) {
        grid.fix(6, index, index % 2 === 0)
        grid.fix(index, 6, index % 2 === 0)
    }
    // The finders, with the light line around them.
    grid.rings(3, 3, 4, '24')
    grid.rings(size - 4, 3, 4, '24')
    grid.rings(3, size - 4, 4, '24')
    const centers = alignment(version)
    const last = centers.length - 1
    for (const [row, y] of centers.entries()) {
        for (const [column, x] of centers.entries()) {
            const isFinder =
                (row === 0 && (column === 0 || column === last)) ||
                (row === last && column === 0)
            if (!isFinder) grid.rings(x, y, 2, '1')
        }
    }
    drawVersion(grid, version)
}

/** The codewords in columns of two modules, up and down from the right. */
function drawData(grid: Grid, data: Uint8Array): void {
    const { size, dark, fixed } = grid
    let bit = 0
    let isUpward = true
    for (let right = size - 1; right > 0; right -= 2) {
        // The vertical timing pattern is no part of the columns.
        if (right === 6) right = 5
        for (let step = 0; step < size; step++) {
            const row = (isUpward ? size - 1 - step : step) * size
            for (const index of [row + right, row + right - 1]) {
                if (fixed[index] === 1) continue
                const byte = data[bit >>> 3] ?? 0
                dark[index] = (byte >>> (7 - (bit % 8))) & 1
                bit++
            }
        }
        isUpward = !isUpward
    }
}

function applyMask({ size, dark, fixed }: Grid, mask: Mask): void {
    for (let index = 0; index < dark.length; index++) {
        if (fixed[index] === 1) continue
        if (mask(index % size, Math.floor(index / size))) {
            dark[index] = 1 - (dark[index] ?? 0)
        }
    }
}

/** Points for the long runs and the likeness to finders in a line. */
function linePenalty(line: string): number {
    let sum = 0
    for (const [run] of line.matchAll(/0{5,}|1{5,}/gu)) sum += run.length - 2
    // What looks like a finder has light modules before or after it.
    for (const { index } of line.matchAll(/(?=1011101)/gu)) {
        const before = line.slice(Math.max(index - 4, 0), index)
        const after = line.slice(index + 7, index + 11)
        if (!before.includes('1') || !after.includes('1')) sum += 40
    }
    return sum
}

/** How hard the modules are to read; the lowest of all masks wins. */
function penalty({ size, dark }: QrModules): number {
    let sum = 0
    let count = 0
    const columns: string[] = Array.from({ length: size }, () => '')
    for (let y = 0; y < size; y++) {
        const row = dark.subarray(y * size, (y + 1) * size)
        sum += linePenalty(row.join(''))
        for (const [x, module] of row.entries()) {
            columns[x] += String(module)
            count += module
            const isBlock =
                x + 1 < size &&
                y + 1 < size &&
                module === row[x + 1] &&
                module === dark[(y + 1) * size + x] &&
                module === dark[(y + 1) * size + x + 1]
            if (isBlock) sum += 3
        }
    }
    for (const column of columns) sum += linePenalty(column)
    const share = (count * 100) / dark.length
    return sum + Math.floor(Math.abs(share - 50) / 5) * 10
}

/** The modules of a version that show `data`, with the best mask. */
export function modules(
    data: Uint8Array,
    version: number,
    level: QrErrorCorrection,
): QrModules {
    const grid = new Grid(version * 4 + 17)
    drawPatterns(grid, version)
    // The format decides which modules are free for the data.
    drawFormat(grid, level, 0)
    drawData(grid, data)
    let best = 0
    let lowest = Infinity
    for (const [index, mask] of MASKS.entries()) {
        applyMask(grid, mask)
        drawFormat(grid, level, index)
        const points = penalty(grid)
        if (points < lowest) {
            best = index
            lowest = points
        }
        // The same mask again takes it away.
        applyMask(grid, mask)
    }
    const mask = MASKS[best]
    if (mask !== undefined) applyMask(grid, mask)
    drawFormat(grid, level, best)
    return grid
}
