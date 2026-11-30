import { describe, expect, test } from 'bun:test'
import { inflateSync } from 'node:zlib'
import { crc32, encodeRgbPng } from '../../lib/png.ts'

describe('crc32', () => {
    test('matches the standard check value', () => {
        expect(crc32(new TextEncoder().encode('123456789'))).toBe(0xcbf43926)
    })
})

describe('encodeRgbPng', () => {
    test('writes signature, header and filtered scanlines', () => {
        const png = encodeRgbPng(2, 1, (x) =>
            x === 0 ? [255, 0, 0] : [0, 0, 255],
        )
        const view = new DataView(png.buffer)
        expect([...png.subarray(0, 8)]).toEqual([
            137, 80, 78, 71, 13, 10, 26, 10,
        ])
        expect(new TextDecoder().decode(png.subarray(12, 16))).toBe('IHDR')
        expect(view.getUint32(16)).toBe(2)
        expect(view.getUint32(20)).toBe(1)

        const idatLength = view.getUint32(33)
        expect(new TextDecoder().decode(png.subarray(37, 41))).toBe('IDAT')
        const pixels = inflateSync(png.subarray(41, 41 + idatLength))
        expect([...pixels]).toEqual([0, 255, 0, 0, 0, 0, 255])
    })
})
