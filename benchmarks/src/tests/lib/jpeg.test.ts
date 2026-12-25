import { describe, expect, test } from 'bun:test'
import { sampleImages } from '../../lib/catalog.ts'
import { encodeJpeg } from '../../lib/jpeg.ts'

function marker(bytes: Uint8Array, code: number): number {
    return bytes.findIndex(
        (byte, index) => byte === 0xff && bytes[index + 1] === code,
    )
}

describe('encodeJpeg', () => {
    test('writes a baseline JFIF file with the frame size', () => {
        const jpeg = encodeJpeg(67, 45, (x, y) => [x * 3, y * 5, 128], 90)
        expect([...jpeg.subarray(0, 2)]).toEqual([0xff, 0xd8])
        expect([...jpeg.subarray(-2)]).toEqual([0xff, 0xd9])
        const frame = marker(jpeg, 0xc0)
        expect(frame).toBeGreaterThan(0)
        const view = new DataView(jpeg.buffer, jpeg.byteOffset + frame)
        // Length, precision 8, height, width, three components.
        expect(view.getUint8(4)).toBe(8)
        expect(view.getUint16(5)).toBe(45)
        expect(view.getUint16(7)).toBe(67)
        expect(view.getUint8(9)).toBe(3)
    })

    test('stuffs 0xFF bytes in the entropy-coded data', () => {
        const noise = encodeJpeg(64, 64, (x, y) => {
            const value = (x * 7919 + y * 104729) % 256
            return [value, 255 - value, (value * 3) % 256]
        })
        const scan = marker(noise, 0xda)
        const data = noise.subarray(scan + 14, -2)
        data.forEach((byte, index) => {
            if (byte === 0xff) expect(data[index + 1]).toBe(0)
        })
    })

    test('the S5 photos and icons are deterministic', () => {
        const first = sampleImages()
        const second = sampleImages()
        expect(Buffer.compare(first.photos[0]!, second.photos[0]!)).toBe(0)
        expect(Buffer.compare(first.icons[0]!, second.icons[0]!)).toBe(0)
        // The icon is an RGBA PNG: color type 6 in IHDR.
        expect(first.icons[0]![25]).toBe(6)
    })
})
