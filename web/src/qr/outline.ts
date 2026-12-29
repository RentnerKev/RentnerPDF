// The dark modules of a QR code as one path. Its subpaths follow the edges of
// whole areas: separate squares would show thin light lines between them on
// many screens and printers.
import type { QrModules } from './Types/qr.types.ts'

/**
 * The ways along the grid, clockwise. `right` and `left` lead from the end of
 * a step to the modules ahead on both sides of the way.
 */
const WAYS = [
    { dx: 1, dy: 0, command: 'h', right: [0, 0], left: [0, -1] },
    { dx: 0, dy: 1, command: 'v', right: [-1, 0], left: [0, 0] },
    { dx: -1, dy: 0, command: 'h-', right: [-1, -1], left: [-1, 0] },
    { dx: 0, dy: -1, command: 'v-', right: [0, -1], left: [-1, -1] },
] as const

/**
 * The path data of the dark modules in units of `scale`, moved by `offset`
 * modules. It goes clockwise around dark areas and the other way around the
 * light ones inside, so that the nonzero rule fills it.
 */
export function outline(
    { size, dark }: QrModules,
    scale: number,
    offset: number,
): string {
    function isDark(x: number, y: number): boolean {
        return x >= 0 && x < size && dark[y * size + x] === 1
    }
    // The dark modules whose upper edge is part of a subpath.
    const seen = new Uint8Array(size * size)
    let path = ''
    for (const [start, module] of dark.entries()) {
        const column = start % size
        const row = Math.floor(start / size)
        if (module === 0 || seen[start] === 1 || isDark(column, row - 1)) {
            continue
        }
        path += `M${(column + offset) * scale} ${(row + offset) * scale}`
        let x = column
        let y = row
        let way = 0
        let length = 0
        do {
            const { dx, dy, command, right, left } = WAYS[way] ?? WAYS[0]
            if (way === 0) seen[y * size + x] = 1
            x += dx
            y += dy
            length++
            // The dark area stays on the right side.
            let next = way
            if (!isDark(x + right[0], y + right[1])) next = (way + 1) % 4
            else if (isDark(x + left[0], y + left[1])) next = (way + 3) % 4
            if (next !== way) {
                path += `${command}${length * scale}`
                way = next
                length = 0
            }
        } while (x !== column || y !== row || way !== 0)
        path += 'z'
    }
    return path
}
