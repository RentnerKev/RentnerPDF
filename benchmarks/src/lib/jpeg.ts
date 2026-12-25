// A minimal baseline JPEG encoder (JFIF, YCbCr 4:4:4, the standard
// quantization and Huffman tables of ITU-T T.81 Annex K), so the benchmark
// generates its photos instead of committing binary fixtures. It favors
// clarity over speed; S5 encodes its photos once per process, before the
// measurement starts.
import type { Rgb } from './png.ts'

const zigzag = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40,
    48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36,
    29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61,
    54, 47, 55, 62, 63,
]

const lumaQuant = [
    16, 11, 10, 16, 24, 40, 51, 61, 12, 12, 14, 19, 26, 58, 60, 55, 14, 13, 16,
    24, 40, 57, 69, 56, 14, 17, 22, 29, 51, 87, 80, 62, 18, 22, 37, 56, 68, 109,
    103, 77, 24, 35, 55, 64, 81, 104, 113, 92, 49, 64, 78, 87, 103, 121, 120,
    101, 72, 92, 95, 98, 112, 100, 103, 99,
]

const chromaQuant = [
    17,
    18,
    24,
    47,
    99,
    99,
    99,
    99,
    18,
    21,
    26,
    66,
    99,
    99,
    99,
    99,
    24,
    26,
    56,
    99,
    99,
    99,
    99,
    99,
    47,
    66,
    99,
    99,
    99,
    99,
    99,
    99,
    ...Array<number>(32).fill(99),
]

interface HuffmanSpec {
    readonly counts: readonly number[]
    readonly symbols: readonly number[]
}

const dcSymbols = Array.from({ length: 12 }, (_, index) => index)

const lumaDc: HuffmanSpec = {
    counts: [0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0],
    symbols: dcSymbols,
}

const chromaDc: HuffmanSpec = {
    counts: [0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0],
    symbols: dcSymbols,
}

const lumaAc: HuffmanSpec = {
    counts: [0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 0x7d],
    symbols: [
        0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05, 0x12, 0x21, 0x31, 0x41, 0x06,
        0x13, 0x51, 0x61, 0x07, 0x22, 0x71, 0x14, 0x32, 0x81, 0x91, 0xa1, 0x08,
        0x23, 0x42, 0xb1, 0xc1, 0x15, 0x52, 0xd1, 0xf0, 0x24, 0x33, 0x62, 0x72,
        0x82, 0x09, 0x0a, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x25, 0x26, 0x27, 0x28,
        0x29, 0x2a, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x43, 0x44, 0x45,
        0x46, 0x47, 0x48, 0x49, 0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59,
        0x5a, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6a, 0x73, 0x74, 0x75,
        0x76, 0x77, 0x78, 0x79, 0x7a, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89,
        0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0xa2, 0xa3,
        0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6,
        0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9,
        0xca, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xe1, 0xe2,
        0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea, 0xf1, 0xf2, 0xf3, 0xf4,
        0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0xfa,
    ],
}

const chromaAc: HuffmanSpec = {
    counts: [0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 0x77],
    symbols: [
        0x00, 0x01, 0x02, 0x03, 0x11, 0x04, 0x05, 0x21, 0x31, 0x06, 0x12, 0x41,
        0x51, 0x07, 0x61, 0x71, 0x13, 0x22, 0x32, 0x81, 0x08, 0x14, 0x42, 0x91,
        0xa1, 0xb1, 0xc1, 0x09, 0x23, 0x33, 0x52, 0xf0, 0x15, 0x62, 0x72, 0xd1,
        0x0a, 0x16, 0x24, 0x34, 0xe1, 0x25, 0xf1, 0x17, 0x18, 0x19, 0x1a, 0x26,
        0x27, 0x28, 0x29, 0x2a, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x43, 0x44,
        0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58,
        0x59, 0x5a, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6a, 0x73, 0x74,
        0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87,
        0x88, 0x89, 0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a,
        0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4,
        0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7,
        0xc8, 0xc9, 0xca, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda,
        0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea, 0xf2, 0xf3, 0xf4,
        0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0xfa,
    ],
}

/** Canonical Huffman codes (T.81 Annex C) by symbol: [code, length]. */
function huffmanCodes({ counts, symbols }: HuffmanSpec) {
    const codes = new Map<number, readonly [number, number]>()
    let code = 0
    let index = 0
    for (let length = 1; length <= 16; length += 1) {
        for (let count = 0; count < (counts[length - 1] ?? 0); count += 1) {
            codes.set(symbols[index] ?? 0, [code, length])
            code += 1
            index += 1
        }
        code <<= 1
    }
    return codes
}

function scaledTable(base: readonly number[], quality: number): number[] {
    const scale = quality < 50 ? 5000 / quality : 200 - quality * 2
    return base.map((value) =>
        Math.min(255, Math.max(1, Math.floor((value * scale + 50) / 100))),
    )
}

/** The cosine terms of the 8 × 8 forward DCT. */
const cosines = Array.from({ length: 64 }, (_, index) => {
    const x = Math.floor(index / 8)
    const u = index % 8
    return Math.cos(((2 * x + 1) * u * Math.PI) / 16)
})

function forwardDct(block: Float64Array): Float64Array {
    const rows = new Float64Array(64)
    for (let y = 0; y < 8; y += 1) {
        for (let u = 0; u < 8; u += 1) {
            let sum = 0
            for (let x = 0; x < 8; x += 1) {
                sum += (block[y * 8 + x] ?? 0) * (cosines[x * 8 + u] ?? 0)
            }
            rows[y * 8 + u] = sum * (u === 0 ? Math.SQRT1_2 : 1) * 0.5
        }
    }
    const out = new Float64Array(64)
    for (let u = 0; u < 8; u += 1) {
        for (let v = 0; v < 8; v += 1) {
            let sum = 0
            for (let y = 0; y < 8; y += 1) {
                sum += (rows[y * 8 + u] ?? 0) * (cosines[y * 8 + v] ?? 0)
            }
            out[v * 8 + u] = sum * (v === 0 ? Math.SQRT1_2 : 1) * 0.5
        }
    }
    return out
}

class BitWriter {
    readonly bytes: number[] = []
    #buffer = 0
    #count = 0

    write(code: number, length: number): void {
        for (let bit = length - 1; bit >= 0; bit -= 1) {
            this.#buffer = (this.#buffer << 1) | ((code >> bit) & 1)
            this.#count += 1
            if (this.#count === 8) this.#flushByte()
        }
    }

    /** Pads the last byte with 1 bits. */
    finish(): void {
        while (this.#count !== 0) this.write(1, 1)
    }

    #flushByte(): void {
        this.bytes.push(this.#buffer)
        // Byte stuffing: 0xFF in entropy-coded data is followed by 0x00.
        if (this.#buffer === 0xff) this.bytes.push(0)
        this.#buffer = 0
        this.#count = 0
    }
}

/** The magnitude category of a coefficient and its value bits. */
function category(value: number): readonly [number, number] {
    const magnitude = Math.abs(value)
    const size = magnitude === 0 ? 0 : Math.floor(Math.log2(magnitude)) + 1
    const bits = value < 0 ? value + (1 << size) - 1 : value
    return [size, bits]
}

interface Component {
    readonly quant: readonly number[]
    readonly dc: Map<number, readonly [number, number]>
    readonly ac: Map<number, readonly [number, number]>
    previousDc: number
}

function encodeBlock(
    writer: BitWriter,
    samples: Float64Array,
    component: Component,
): void {
    const coefficients = forwardDct(samples)
    const quantized = zigzag.map((natural) =>
        Math.round(
            (coefficients[natural] ?? 0) / (component.quant[natural] ?? 1),
        ),
    )
    function emit(
        table: Map<number, readonly [number, number]>,
        symbol: number,
    ) {
        const [code, length] = table.get(symbol) ?? [0, 0]
        writer.write(code, length)
    }
    const dc = quantized[0] ?? 0
    const [dcSize, dcBits] = category(dc - component.previousDc)
    component.previousDc = dc
    emit(component.dc, dcSize)
    writer.write(dcBits, dcSize)
    let zeros = 0
    for (let index = 1; index < 64; index += 1) {
        const value = quantized[index] ?? 0
        if (value === 0) {
            zeros += 1
            continue
        }
        while (zeros >= 16) {
            emit(component.ac, 0xf0)
            zeros -= 16
        }
        const [size, bits] = category(value)
        emit(component.ac, (zeros << 4) | size)
        writer.write(bits, size)
        zeros = 0
    }
    if (zeros > 0) emit(component.ac, 0x00)
}

function segment(marker: number, body: readonly number[]): number[] {
    return [
        0xff,
        marker,
        (body.length + 2) >> 8,
        (body.length + 2) & 0xff,
        ...body,
    ]
}

function huffmanSegment(classAndId: number, spec: HuffmanSpec): number[] {
    return [classAndId, ...spec.counts, ...spec.symbols]
}

/** Encodes a baseline JPEG of `width` × `height` pixels at `quality` (1–100). */
export function encodeJpeg(
    width: number,
    height: number,
    pixel: (x: number, y: number) => Rgb,
    quality = 85,
): Uint8Array {
    const luma = scaledTable(lumaQuant, quality)
    const chroma = scaledTable(chromaQuant, quality)
    const components: Component[] = [
        {
            quant: luma,
            dc: huffmanCodes(lumaDc),
            ac: huffmanCodes(lumaAc),
            previousDc: 0,
        },
        {
            quant: chroma,
            dc: huffmanCodes(chromaDc),
            ac: huffmanCodes(chromaAc),
            previousDc: 0,
        },
        {
            quant: chroma,
            dc: huffmanCodes(chromaDc),
            ac: huffmanCodes(chromaAc),
            previousDc: 0,
        },
    ]
    const writer = new BitWriter()
    const planes = [
        new Float64Array(64),
        new Float64Array(64),
        new Float64Array(64),
    ]
    for (let blockY = 0; blockY < height; blockY += 8) {
        for (let blockX = 0; blockX < width; blockX += 8) {
            for (let index = 0; index < 64; index += 1) {
                // Edge blocks repeat the last row and column.
                const x = Math.min(blockX + (index % 8), width - 1)
                const y = Math.min(blockY + Math.floor(index / 8), height - 1)
                const [r, g, b] = pixel(x, y)
                planes[0]![index] = 0.299 * r + 0.587 * g + 0.114 * b - 128
                planes[1]![index] = -0.168736 * r - 0.331264 * g + 0.5 * b
                planes[2]![index] = 0.5 * r - 0.418688 * g - 0.081312 * b
            }
            components.forEach((component, index) =>
                encodeBlock(writer, planes[index]!, component),
            )
        }
    }
    writer.finish()
    const bytes = [
        0xff,
        0xd8,
        ...segment(
            0xe0,
            [0x4a, 0x46, 0x49, 0x46, 0, 1, 1, 0, 0, 1, 0, 1, 0, 0],
        ),
        ...segment(0xdb, [0, ...zigzag.map((natural) => luma[natural] ?? 1)]),
        ...segment(0xdb, [1, ...zigzag.map((natural) => chroma[natural] ?? 1)]),
        ...segment(0xc0, [
            8,
            height >> 8,
            height & 0xff,
            width >> 8,
            width & 0xff,
            3,
            ...[1, 2, 3].flatMap((id) => [id, 0x11, id === 1 ? 0 : 1]),
        ]),
        ...segment(0xc4, [
            ...huffmanSegment(0x00, lumaDc),
            ...huffmanSegment(0x10, lumaAc),
            ...huffmanSegment(0x01, chromaDc),
            ...huffmanSegment(0x11, chromaAc),
        ]),
        ...segment(0xda, [3, 1, 0x00, 2, 0x11, 3, 0x11, 0, 63, 0]),
    ]
    const out = new Uint8Array(bytes.length + writer.bytes.length + 2)
    out.set(bytes, 0)
    out.set(writer.bytes, bytes.length)
    out.set([0xff, 0xd9], bytes.length + writer.bytes.length)
    return out
}
