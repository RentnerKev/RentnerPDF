import { deflateSync } from 'node:zlib'

const crcTable = Uint32Array.from({ length: 256 }, (_, index) => {
    let value = index
    for (let bit = 0; bit < 8; bit += 1) {
        value = value & 1 ? 0xedb88320 ^ (value >>> 1) : value >>> 1
    }
    return value >>> 0
})

export function crc32(bytes: Uint8Array): number {
    let crc = 0xffffffff
    for (const byte of bytes) {
        crc = (crcTable[(crc ^ byte) & 0xff] ?? 0) ^ (crc >>> 8)
    }
    return (crc ^ 0xffffffff) >>> 0
}

function chunk(type: string, data: Uint8Array): Uint8Array {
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
type Rgba = readonly [number, number, number, number]

/** Encodes an opaque 8-bit RGB PNG; used to generate the benchmark logo without binary fixtures. */
export function encodeRgbPng(
    width: number,
    height: number,
    pixel: (x: number, y: number) => Rgb,
): Uint8Array {
    return encodePng(width, height, 3, pixel)
}

/** Encodes an 8-bit RGBA PNG (alpha channel), for the S5 images. */
export function encodeRgbaPng(
    width: number,
    height: number,
    pixel: (x: number, y: number) => Rgba,
): Uint8Array {
    return encodePng(width, height, 4, pixel)
}

function encodePng(
    width: number,
    height: number,
    channels: 3 | 4,
    pixel: (x: number, y: number) => readonly number[],
): Uint8Array {
    const stride = width * channels + 1
    const raw = new Uint8Array(stride * height)
    for (let y = 0; y < height; y += 1) {
        // Filter type 0 (none) at the start of every scanline.
        for (let x = 0; x < width; x += 1) {
            raw.set(
                pixel(x, y).slice(0, channels),
                y * stride + 1 + x * channels,
            )
        }
    }
    const header = new Uint8Array(13)
    const view = new DataView(header.buffer)
    view.setUint32(0, width)
    view.setUint32(4, height)
    // Bit depth 8, color type 2 (RGB) or 6 (RGBA).
    header.set([8, channels === 3 ? 2 : 6, 0, 0, 0], 8)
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
