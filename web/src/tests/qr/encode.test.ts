import { describe, expect, test } from 'bun:test'
import { capacity } from '../../qr/blocks.ts'
import { encodeQr } from '../../qr/encode.ts'
import { outline } from '../../qr/outline.ts'
import { characters, segmentBits } from '../../qr/segments.ts'
import type { QrErrorCorrection, QrModules } from '../../qr/Types/qr.types.ts'
import { scanModules } from './scan.ts'

const levels = ['L', 'M', 'Q', 'H'] as const

function encoded(text: string, level: QrErrorCorrection = 'M'): QrModules {
    const code = encodeQr(text, level)
    if (code === undefined) throw new Error('the text is too long')
    return code
}

function version(text: string, level?: QrErrorCorrection): number {
    return (encoded(text, level).size - 17) / 4
}

/** Small letters that fill a version with one segment of bytes. */
function filling(wanted: number, level: QrErrorCorrection): string {
    const header = wanted < 10 ? 12 : 20
    const length = Math.floor((capacity(wanted, level) - header) / 8)
    return Array.from({ length }, (_, index) =>
        String.fromCodePoint(97 + ((index * 7 + (index % 11)) % 26)),
    ).join('')
}

/** The modules inside a path, by the nonzero rule. */
function insides(path: string, size: number): Uint8Array {
    const edges = new Int8Array((size + 1) * size)
    let x = 0
    let y = 0
    for (const [, command, numbers = ''] of path.matchAll(
        /([Mhv])([-\d ]+)/gu,
    )) {
        const [first = 0, second = 0] = numbers.split(' ').map(Number)
        if (command === 'M') {
            x = first
            y = second
        } else if (command === 'h') {
            x += first
        } else {
            const step = Math.sign(first)
            for (const end = y + first; y !== end; y += step) {
                const row = step > 0 ? y : y - 1
                const index = row * (size + 1) + x
                edges[index] = (edges[index] ?? 0) + step
            }
        }
    }
    const result = new Uint8Array(size * size)
    for (let row = 0; row < size; row++) {
        let winding = 0
        for (let column = 0; column < size; column++) {
            winding += edges[row * (size + 1) + column] ?? 0
            result[row * size + column] = winding === 0 ? 0 : 1
        }
    }
    return result
}

/** The bits of the best way to split a text into modes, by trying all. */
function fewestBits(text: string, countBits: readonly number[]): number {
    const modes = [
        { allowed: /^\d+$/u, bits: (n: number) => Math.ceil((n * 10) / 3) },
        {
            allowed: /^[\dA-Z $%*+\-./:]+$/u,
            bits: (n: number) => Math.ceil(n * 5.5),
        },
        { allowed: /^[^]+$/u, bits: (n: number) => n * 8 },
    ]
    if (text === '') return 0
    let best = Infinity
    for (let end = 1; end <= text.length; end++) {
        const part = text.slice(0, end)
        for (const [index, { allowed, bits }] of modes.entries()) {
            if (!allowed.test(part)) continue
            const cost = 4 + (countBits[index] ?? 0) + bits(end)
            best = Math.min(best, cost + fewestBits(text.slice(end), countBits))
        }
    }
    return best
}

describe('QR codes', () => {
    // Versions with every kind of pattern and every length of the counters.
    // All 160 combinations were read back with ZXing-C++ when this was written.
    test.each([1, 2, 6, 7, 9, 10, 14, 21, 26, 27, 32, 40])(
        'version %i is read back with every level and filled completely',
        (wanted) => {
            for (const level of levels) {
                const text = filling(wanted, level)
                const code = encoded(text, level)
                expect(code.size).toBe(wanted * 4 + 17)
                expect(scanModules(code)).toBe(text)
            }
        },
    )

    test('the capacities are those of the standard', () => {
        const capacities = [
            // Digits, digits with capital letters, and bytes.
            ['1'.repeat(41), 'A'.repeat(25), 'a'.repeat(17), 'L', 1],
            ['1'.repeat(34), 'A'.repeat(20), 'a'.repeat(14), 'M', 1],
            ['1'.repeat(27), 'A'.repeat(16), 'a'.repeat(11), 'Q', 1],
            ['1'.repeat(17), 'A'.repeat(10), 'a'.repeat(7), 'H', 1],
            ['1'.repeat(652), 'A'.repeat(395), 'a'.repeat(271), 'L', 10],
            ['1'.repeat(1101), 'A'.repeat(667), 'a'.repeat(458), 'L', 14],
        ] as const
        for (const [digits, capitals, bytes, level, wanted] of capacities) {
            for (const text of [digits, capitals, bytes]) {
                expect(version(text, level)).toBe(wanted)
                expect(version(text + text.slice(0, 1), level)).toBe(wanted + 1)
            }
        }
    })

    test('a text beyond the largest version has no code', () => {
        for (const [text, level] of [
            ['1'.repeat(7089), 'L'],
            ['A'.repeat(4296), 'L'],
            ['a'.repeat(2953), 'L'],
            ['a'.repeat(1273), 'H'],
        ] as const) {
            expect(version(text, level)).toBe(40)
            expect(encodeQr(text + text.slice(0, 1), level)).toBeUndefined()
        }
    })

    test('a huge text fails before it takes memory', () => {
        const text = 'a'.repeat(100_000_000)
        const start = performance.now()
        expect(encodeQr(text, 'L')).toBeUndefined()
        expect(performance.now() - start).toBeLessThan(100)
    })

    test('changes the mode only where that makes the code smaller', () => {
        const texts = [
            'a12345',
            'AB1234567',
            'ab12AB',
            'A1b2C3d4',
            '123abc456',
            'AAAAAAAA1',
            '0000000a00',
            'aBCDEFGHIj',
        ]
        for (const text of texts) {
            for (const [group, countBits] of [
                [10, 9, 8],
                [12, 11, 16],
                [14, 13, 16],
            ].entries()) {
                expect(segmentBits(characters(text), group)).toHaveLength(
                    fewestBits(text, countBits),
                )
            }
        }
        // One segment of bytes would need a larger code.
        const mixed = `order ${'1234567890'.repeat(4)} ${'ABC-'.repeat(8)}`
        expect(scanModules(encoded(mixed))).toBe(mixed)
        expect(version(mixed)).toBeLessThan(version('x'.repeat(mixed.length)))
    })

    test('umlauts, signs and emoji are read back', () => {
        for (const text of [
            'Grüße aus Großwallstadt, 12,50 €',
            'Ελληνικά, кириллица, 日本語',
            'Danke 👩‍👩‍👧 1234567890',
            'WIFI:T:WPA;S:Gäste;P:1234567890123456;;',
        ]) {
            expect(scanModules(encoded(text))).toBe(text)
        }
    })

    test('the outline covers exactly the dark modules', () => {
        for (const wanted of [1, 7, 20]) {
            const code = encoded(filling(wanted, 'M'))
            const path = outline(code, 1, 0)
            expect(insides(path, code.size)).toEqual(code.dark)
        }
    })

    test('the outline moves by whole modules and scales', () => {
        const { size } = encoded('1')
        const path = outline(encoded('1'), 2, 4)
        // The first finder: seven modules, four from the edge.
        expect(path.startsWith('M8 8h14v14h-14v-14z')).toBe(true)
        expect(insides(outline(encoded('1'), 1, 0), size)).toEqual(
            encoded('1').dark,
        )
    })
})
