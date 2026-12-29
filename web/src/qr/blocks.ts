// The codewords of a QR code: its bits filled up to the capacity, split into
// blocks with their Reed-Solomon error correction and interleaved (ISO/IEC
// 18004, 7.4.9, 7.5 and 7.6).
import { pushBits } from './segments.ts'
import type { Bits, QrErrorCorrection } from './Types/qr.types.ts'

/** Error correction codewords per block of the versions 1 to 40. */
const CODEWORDS: Record<QrErrorCorrection, string> = {
    L: '7 10 15 20 26 18 20 24 30 18 20 24 26 30 22 24 28 30 28 28 28 28 30 30 26 28 30 30 30 30 30 30 30 30 30 30 30 30 30 30',
    M: '10 16 26 18 24 16 18 22 22 26 30 22 22 24 24 28 28 26 26 26 26 28 28 28 28 28 28 28 28 28 28 28 28 28 28 28 28 28 28 28',
    Q: '13 22 18 26 18 24 18 22 20 24 28 26 24 20 30 24 28 28 26 30 28 30 30 30 30 28 30 30 30 30 30 30 30 30 30 30 30 30 30 30',
    H: '17 28 22 16 22 28 26 26 24 28 24 28 22 24 24 30 28 28 26 28 30 24 30 30 30 30 30 30 30 30 30 30 30 30 30 30 30 30 30 30',
}

/** Blocks of the versions 1 to 40. */
const BLOCKS: Record<QrErrorCorrection, string> = {
    L: '1 1 1 1 1 2 2 2 2 4 4 4 4 4 6 6 6 6 7 8 8 9 9 10 12 12 12 13 14 15 16 17 18 19 19 20 21 22 24 25',
    M: '1 1 1 2 2 4 4 4 5 5 5 8 9 9 10 10 11 13 14 16 17 17 18 20 21 23 25 26 28 29 31 33 35 37 38 40 43 45 47 49',
    Q: '1 1 2 2 4 4 6 6 8 8 8 10 12 16 12 17 16 18 21 20 23 23 25 27 29 34 34 35 38 40 43 45 48 51 53 56 59 62 65 68',
    H: '1 1 2 4 4 4 5 6 8 8 11 11 16 16 18 16 19 21 25 25 25 34 30 32 35 37 40 42 45 48 51 54 57 60 63 66 70 74 77 81',
}

function entry(list: string, version: number): number {
    return Number(list.split(' ')[version - 1])
}

/** All codewords of a version: its modules without the fixed patterns. */
function allCodewords(version: number): number {
    let modules = (16 * version + 128) * version + 64
    if (version > 1) {
        const patterns = Math.floor(version / 7) + 2
        modules -= (25 * patterns - 10) * patterns - 55
        if (version > 6) modules -= 36
    }
    return Math.floor(modules / 8)
}

/** The bits that a version holds besides its error correction. */
export function capacity(version: number, level: QrErrorCorrection): number {
    const correction =
        entry(CODEWORDS[level], version) * entry(BLOCKS[level], version)
    return (allCodewords(version) - correction) * 8
}

/** The product of two numbers of GF(2^8) modulo x^8 + x^4 + x^3 + x^2 + 1. */
function multiply(a: number, b: number): number {
    let product = 0
    for (let bit = 7; bit >= 0; bit--) {
        product = (product << 1) ^ ((product >>> 7) * 0x11d)
        if ((b >>> bit) & 1) product ^= a
    }
    return product
}

/** The generator polynomial of a degree, without its leading 1. */
function generator(degree: number): Uint8Array {
    const result = new Uint8Array(degree)
    result[degree - 1] = 1
    let root = 1
    for (let step = 0; step < degree; step++) {
        for (let index = 0; index < degree; index++) {
            result[index] =
                multiply(result[index] ?? 0, root) ^ (result[index + 1] ?? 0)
        }
        root = multiply(root, 2)
    }
    return result
}

function correctionOf(data: Uint8Array, divisor: Uint8Array): Uint8Array {
    const result = new Uint8Array(divisor.length)
    for (const byte of data) {
        const factor = byte ^ (result[0] ?? 0)
        result.copyWithin(0, 1)
        result[result.length - 1] = 0
        if (factor === 0) continue
        for (const [index, coefficient] of divisor.entries()) {
            result[index] = (result[index] ?? 0) ^ multiply(coefficient, factor)
        }
    }
    return result
}

/** The bits as codewords: the end mark, whole bytes and two filling ones. */
function filled(bits: Bits, bytes: number): Uint8Array {
    const all = [...bits]
    pushBits(all, 0, Math.min(4, bytes * 8 - all.length))
    pushBits(all, 0, (8 - (all.length % 8)) % 8)
    const data = new Uint8Array(bytes)
    for (const [index, bit] of all.entries()) {
        data[index >>> 3] =
            (data[index >>> 3] ?? 0) | (bit << (7 - (index % 8)))
    }
    for (let index = all.length / 8, odd = true; index < bytes; index++) {
        data[index] = odd ? 0xec : 0x11
        odd = !odd
    }
    return data
}

/** Takes one byte from every block after the other, as far as they have one. */
function interleaved(blocks: readonly Uint8Array[]): number[] {
    const longest = blocks.at(-1)?.length ?? 0
    const result: number[] = []
    for (let index = 0; index < longest; index++) {
        for (const block of blocks) {
            const byte = block[index]
            if (byte !== undefined) result.push(byte)
        }
    }
    return result
}

/** All codewords of a code in the order in which it shows them. */
export function codewords(
    bits: Bits,
    version: number,
    level: QrErrorCorrection,
): Uint8Array {
    const data = filled(bits, capacity(version, level) / 8)
    const divisor = generator(entry(CODEWORDS[level], version))
    const count = entry(BLOCKS[level], version)
    // The last blocks have one byte more than the first ones.
    const short = Math.floor(data.length / count)
    const longer = data.length % count
    const blocks: Uint8Array[] = []
    let start = 0
    for (let index = 0; index < count; index++) {
        const end = start + short + (index < count - longer ? 0 : 1)
        blocks.push(data.subarray(start, end))
        start = end
    }
    return Uint8Array.from([
        ...interleaved(blocks),
        ...interleaved(blocks.map((block) => correctionOf(block, divisor))),
    ])
}
