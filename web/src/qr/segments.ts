// The text of a QR code as bits (ISO/IEC 18004, 7.4). Digits and capital
// letters take less space than bytes, but every change of the mode costs a
// header, so the shortest way through the text decides.
import type { Bits } from './Types/qr.types.ts'

const ALPHANUMERIC = '0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:'

const NUMERIC_MODE = 0
const ALPHANUMERIC_MODE = 1
const BYTE_MODE = 2
const MODES = [NUMERIC_MODE, ALPHANUMERIC_MODE, BYTE_MODE]

/** The bits of the length of a segment by mode, for each group of versions. */
const COUNT_BITS = [
    [10, 9, 8],
    [12, 11, 16],
    [14, 13, 16],
]

/** One character: its UTF-8 bytes and its value in the alphanumeric mode. */
interface Character {
    readonly text: string
    readonly bytes: Uint8Array
    readonly alphanumeric: number
}

/** The characters of a text, split only once for all groups of versions. */
export function characters(text: string): Character[] {
    const encoder = new TextEncoder()
    return Array.from(text, (character) => ({
        text: character,
        bytes: encoder.encode(character),
        alphanumeric: ALPHANUMERIC.indexOf(character),
    }))
}

/** The sixths of a bit that a character takes; infinite if the mode lacks it. */
function cost(mode: number, { bytes, alphanumeric }: Character): number {
    if (mode === BYTE_MODE) return bytes.length * 48
    if (alphanumeric < 0) return Infinity
    if (mode === ALPHANUMERIC_MODE) return 33
    return alphanumeric < 10 ? 20 : Infinity
}

/** The mode of every character on the shortest way through the text. */
function shortestModes(
    text: readonly Character[],
    countBits: readonly number[],
): Uint8Array {
    const headers = MODES.map((mode) => (4 + (countBits[mode] ?? 0)) * 6)
    // Where the way to each mode after each character came from.
    const origins = new Uint8Array(text.length * MODES.length)
    let costs = headers
    for (const [index, character] of text.entries()) {
        // A character ends in its mode, and the next one can change it. A
        // segment before the change takes whole bits.
        const ends = MODES.map(
            (mode) => (costs[mode] ?? 0) + cost(mode, character),
        )
        costs = MODES.map((mode) => {
            let best = ends[mode] ?? Infinity
            let origin = mode
            for (const from of MODES) {
                const change =
                    Math.ceil((ends[from] ?? Infinity) / 6) * 6 +
                    (headers[mode] ?? 0)
                if (from !== mode && change < best) {
                    best = change
                    origin = from
                }
            }
            origins[index * MODES.length + mode] = origin
            return best
        })
    }
    const modes = new Uint8Array(text.length)
    let mode = costs.indexOf(Math.min(...costs))
    for (let index = text.length - 1; index >= 0; index--) {
        mode = origins[index * MODES.length + mode] ?? mode
        modes[index] = mode
    }
    return modes
}

export function pushBits(bits: Bits, value: number, count: number): void {
    for (let bit = count - 1; bit >= 0; bit--) bits.push((value >>> bit) & 1)
}

/** Digits in groups of three take 10 bits, and a rest of two or one 7 or 4. */
function pushNumeric(bits: Bits, digits: string): void {
    for (let start = 0; start < digits.length; start += 3) {
        const group = digits.slice(start, start + 3)
        pushBits(bits, Number(group), group.length * 3 + 1)
    }
}

/** Two alphanumeric characters take 11 bits, and a last one 6. */
function pushAlphanumeric(bits: Bits, text: readonly Character[]): void {
    for (let start = 0; start < text.length; start += 2) {
        const first = text[start]?.alphanumeric ?? 0
        const second = text[start + 1]?.alphanumeric
        if (second === undefined) pushBits(bits, first, 6)
        else pushBits(bits, first * 45 + second, 11)
    }
}

function pushSegment(
    bits: Bits,
    mode: number,
    text: readonly Character[],
    countBits: readonly number[],
): void {
    const length =
        mode === BYTE_MODE
            ? text.reduce((sum, { bytes }) => sum + bytes.length, 0)
            : text.length
    pushBits(bits, 1 << mode, 4)
    pushBits(bits, length, countBits[mode] ?? 0)
    if (mode === NUMERIC_MODE) {
        pushNumeric(bits, text.map((character) => character.text).join(''))
    } else if (mode === ALPHANUMERIC_MODE) {
        pushAlphanumeric(bits, text)
    } else {
        for (const { bytes } of text) {
            for (const byte of bytes) pushBits(bits, byte, 8)
        }
    }
}

/**
 * The shortest bits of a text for one group of versions: 0 for the versions 1
 * to 9, 1 for 10 to 26 and 2 for 27 to 40.
 */
export function segmentBits(text: readonly Character[], group: number): Bits {
    const countBits = COUNT_BITS[group] ?? []
    const modes = shortestModes(text, countBits)
    const bits: Bits = []
    let start = 0
    for (let end = 1; end <= text.length; end++) {
        const mode = modes[start] ?? BYTE_MODE
        if (end < text.length && modes[end] === mode) continue
        pushSegment(bits, mode, text.slice(start, end), countBits)
        start = end
    }
    return bits
}
