import { writeFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'

// Writes fixtures/pdf/letterhead-features.pdf: an A4 page written by hand
// with what stationery from other programs uses and RentnerPDF itself never
// writes: fills and dashed strokes, clip paths, fill opacity, a luminosity
// soft mask, a blend mode, axial, radial and function-based shadings (with
// `sh` and as patterns, filled and stroked), colored and uncolored tiling
// patterns, an RGB image, a gray image with a soft mask, a stencil mask and
// a Type 3 font. Documents with a standard draw letterheads again with
// the PDF writer (core/crates/rentnerpdf/src/pdf/letterhead.rs); the letterhead
// tests compare that with the embedded page, and `scripts/validate-pdf.ts`
// checks it with veraPDF. Run `bun scripts/generate-letterhead-features.ts`
// only to change it deliberately.

const encoder = new TextEncoder()

const stream = (dictionary: string, data: Uint8Array | string): Uint8Array => {
    const bytes = typeof data === 'string' ? encoder.encode(data) : data
    return concat([
        encoder.encode(`<<${dictionary}/Length ${bytes.length}>>\nstream\n`),
        bytes,
        encoder.encode('\nendstream'),
    ])
}

const concat = (parts: Uint8Array[]): Uint8Array => {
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

/** A PDF of `objects` (object 1 is the catalog) with a cross-reference table. */
const pdf = (objects: Uint8Array[]): Uint8Array => {
    const header = encoder.encode('%PDF-1.7\n')
    const parts: Uint8Array[] = [header]
    let length = header.length
    const offsets: number[] = []
    objects.forEach((object, index) => {
        offsets.push(length)
        const part = concat([
            encoder.encode(`${index + 1} 0 obj\n`),
            object,
            encoder.encode('\nendobj\n'),
        ])
        parts.push(part)
        length += part.length
    })
    const entries = offsets
        .map((offset) => `${String(offset).padStart(10, '0')} 00000 n \n`)
        .join('')
    parts.push(
        encoder.encode(
            `xref\n0 ${objects.length + 1}\n0000000000 65535 f \n${entries}` +
                `trailer\n<</Size ${objects.length + 1}/Root 1 0 R>>\nstartxref\n${length}\n%%EOF\n`,
        ),
    )
    return concat(parts)
}

const axial =
    '<</ShadingType 2/ColorSpace/DeviceRGB/Coords[300 0 500 0]/Function<</FunctionType 2/Domain[0 1]/C0[1 0 0]/C1[0 0 1]/N 1>>/Extend[true true]>>'
const radial =
    '<</ShadingType 3/ColorSpace/DeviceRGB/Coords[450 650 0 450 650 80]/Function<</FunctionType 2/Domain[0 1]/C0[1 1 0]/C1[0 0.5 0]/N 1>>/Extend[false false]>>'
const functionBased =
    '<</ShadingType 1/ColorSpace/DeviceRGB/Domain[0 1 0 1]/Matrix[200 0 0 180 40 560]/Function 11 0 R>>'

const resources = [
    '/ExtGState<</G0<</ca 0.5>>/G1<</SMask<</S/Luminosity/G 6 0 R>>>>/G2<</BM/Multiply>>>>',
    '/ColorSpace<</CS0[/Pattern/DeviceRGB]>>',
    `/Shading<</Sh0 ${axial}/Sh1 ${radial}/Sh2 ${functionBased}>>`,
    `/Pattern<</P0 5 0 R/P1<</PatternType 2/Shading ${axial}>>/P2<</PatternType 2/Shading ${functionBased}>>/P3 12 0 R>>`,
    '/XObject<</Im0 7 0 R/Im1 8 0 R/Im2 9 0 R>>',
    '/Font<</T3 13 0 R>>',
].join('')

const content = [
    'q 1 0 0 rg 20 20 120 120 re f Q',
    'q /G0 gs 0 0 1 rg 80 80 120 120 re f Q',
    'q 300 20 200 120 re W n /Sh0 sh Q',
    'q 380 560 140 180 re W n /Sh1 sh Q',
    'q 40 560 200 180 re W n /Sh2 sh Q',
    'q /Pattern cs /P0 scn 20 200 160 160 re f Q',
    'q /Pattern cs /P1 scn 300 200 200 160 re f Q',
    'q /CS0 cs 0 0.4 1 /P3 scn 200 20 80 80 re f Q',
    'q /G1 gs 0 0.6 0 rg 110 110 120 120 re f Q',
    'q 80 0 0 80 220 400 cm /Im0 Do Q',
    'q 0.5 0 0.5 rg 120 0 0 30 40 420 cm /Im1 Do Q',
    'q 80 0 0 80 400 400 cm /Im2 Do Q',
    'q 3 w 1 0 1 RG [6 3] 0 d 20 800 m 575 800 l S Q',
    'q /G2 gs 1 1 0 rg 60 60 120 120 re f Q',
    'q 8 w /Pattern CS /P1 SCN 300 380 m 500 380 l S Q',
    'q 10 w /Pattern CS /P2 SCN 40 640 m 240 640 l S Q',
    'q 0 0.3 0.6 rg BT /T3 24 Tf 320 160 Td (abab) Tj ET Q',
].join('\n')

const objects = [
    // 1–4: catalog, page tree, page, content.
    encoder.encode('<</Type/Catalog/Pages 2 0 R>>'),
    encoder.encode('<</Type/Pages/Kids[3 0 R]/Count 1>>'),
    encoder.encode(
        `<</Type/Page/Parent 2 0 R/MediaBox[0 0 595 842]/Resources<<${resources}>>/Contents 4 0 R>>`,
    ),
    stream('', content),
    // 5: a colored tiling pattern.
    stream(
        '/Type/Pattern/PatternType 1/PaintType 1/TilingType 1/BBox[0 0 10 10]/XStep 10/YStep 10/Resources<<>>',
        '1 0.5 0 rg 0 0 5 5 re f',
    ),
    // 6: the group of the luminosity soft mask.
    stream(
        '/Type/XObject/Subtype/Form/BBox[0 0 595 842]/Group<</S/Transparency/CS/DeviceGray>>/Resources<<>>',
        '1 g 110 110 60 120 re f',
    ),
    // 7: a 2 × 2 RGB image.
    stream(
        '/Type/XObject/Subtype/Image/Width 2/Height 2/ColorSpace/DeviceRGB/BitsPerComponent 8',
        new Uint8Array([255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255]),
    ),
    // 8: a stencil mask.
    stream(
        '/Type/XObject/Subtype/Image/Width 8/Height 2/ImageMask true/BitsPerComponent 1',
        new Uint8Array([0b1010_1010, 0b0101_0101]),
    ),
    // 9–10: a gray image and its soft mask.
    stream(
        '/Type/XObject/Subtype/Image/Width 2/Height 2/ColorSpace/DeviceGray/BitsPerComponent 8/SMask 10 0 R',
        new Uint8Array([0, 85, 170, 255]),
    ),
    stream(
        '/Type/XObject/Subtype/Image/Width 2/Height 2/ColorSpace/DeviceGray/BitsPerComponent 8',
        new Uint8Array([255, 128, 64, 0]),
    ),
    // 11: the function of the function-based shading.
    stream(
        '/FunctionType 4/Domain[0 1 0 1]/Range[0 1 0 1 0 1]',
        '{ 2 copy add 2 div }',
    ),
    // 12: an uncolored tiling pattern.
    stream(
        '/Type/Pattern/PatternType 1/PaintType 2/TilingType 1/BBox[0 0 8 8]/XStep 8/YStep 8/Resources<<>>',
        '0 0 4 4 re f',
    ),
    // 13–15: a Type 3 font with a square and a triangle.
    encoder.encode(
        '<</Type/Font/Subtype/Type3/FontBBox[0 0 1000 1000]/FontMatrix[0.001 0 0 0.001 0 0]' +
            '/CharProcs<</square 14 0 R/triangle 15 0 R>>' +
            '/Encoding<</Type/Encoding/Differences[97/square/triangle]>>' +
            '/FirstChar 97/LastChar 98/Widths[1000 1000]/Resources<<>>>>',
    ),
    stream('', '1000 0 0 0 800 800 d1 100 0 600 800 re f'),
    stream('', '1000 0 0 0 800 800 d1 0 0 m 800 0 l 400 800 l f'),
]

const target = fileURLToPath(
    new URL('../fixtures/pdf/letterhead-features.pdf', import.meta.url),
)
writeFileSync(target, pdf(objects))
console.log(`wrote ${target}`)
