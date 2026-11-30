import { deflateSync } from 'node:zlib'

const crcTable = Uint32Array.from({ length: 256 }, (_, index) => {
    let value = index
    for (let bit = 0; bit < 8; bit += 1) {
        value = value & 1 ? 0xedb88320 ^ (value >>> 1) : value >>> 1
    }
    return value >>> 0
})

export const crc32 = (bytes: Uint8Array): number => {
    let crc = 0xffffffff
    for (const byte of bytes) {
        crc = (crcTable[(crc ^ byte) & 0xff] ?? 0) ^ (crc >>> 8)
    }
    return (crc ^ 0xffffffff) >>> 0
}

const chunk = (type: string, data: Uint8Array): Uint8Array => {
    const body = new Uint8Array(4 + data.length)
    body.set(new TextEncoder().encode(type), 0)
    body.set(data, 4)
    const out = new Uint8Array(12 + data.length)
    const view = new DataView(out.buffer)
    view.setUint32(0, data.length)
    out.set(body, 4)
    view.setUint32(8 + data.length, crc32(body))
    return out
}

export type Rgb = readonly [number, number, number]

/** Encodes an opaque 8-bit RGB PNG; used to generate the benchmark logo without binary fixtures. */
export const encodeRgbPng = (
    width: number,
    height: number,
    pixel: (x: number, y: number) => Rgb,
): Uint8Array => {
    const stride = width * 3 + 1
    const raw = new Uint8Array(stride * height)
    for (let y = 0; y < height; y += 1) {
        // Filter type 0 (none) at the start of every scanline.
        for (let x = 0; x < width; x += 1) {
            const [r, g, b] = pixel(x, y)
            raw.set([r, g, b], y * stride + 1 + x * 3)
        }
    }
    const header = new Uint8Array(13)
    const view = new DataView(header.buffer)
    view.setUint32(0, width)
    view.setUint32(4, height)
    header.set([8, 2, 0, 0, 0], 8) // bit depth 8, color type RGB
    const signature = Uint8Array.from([137, 80, 78, 71, 13, 10, 26, 10])
    const parts = [
        signature,
        chunk('IHDR', header),
        chunk('IDAT', deflateSync(raw)),
        chunk('IEND', new Uint8Array(0)),
    ]
    const out = new Uint8Array(
        parts.reduce((sum, part) => sum + part.length, 0),
    )
    let offset = 0
    for (const part of parts) {
        out.set(part, offset)
        offset += part.length
    }
    return out
}
