// A PDF with a JPEG 2000 and a JBIG2 image, whose decoders the viewer loads
// on demand.

function hex(digits: string) {
    return Uint8Array.fromHex(digits)
}

/** 8 × 8 pixels in medium gray: a codestream without any coded data. */
const jpeg2000 = hex(
    'ff4fff510029000000000008000000080000000000000000000000080000000800000000000000000001070101ff52000c00000001000004040001ff5c00044040ff90000a00000000000e0001ff93ffd9',
)
/** 32 × 32 white pixels with 32 black dots, drawn with a symbol of `globals`. */
const jbig2 = hex(
    '00000000300001000000130000002000000020000000000000000000000000000002062001010000001c0000002000000020000000000000000000000000000028caa1ac0000',
)
const globals = hex('000000010000010000000f000100000001000000015f80800040')
export const jbig2Dots = 32

const latin1 = new TextEncoder()
function image(size: number, filter: string) {
    return `/Type /XObject /Subtype /Image /Width ${size} /Height ${size} /ColorSpace /DeviceGray ${filter}`
}

/**
 * One page of 100 × 100 points: the JPEG 2000 image fills the 40 × 40 points
 * in the lower left corner, the JBIG2 image has one point per pixel at
 * (60, 60).
 */
export function imageFile(): Uint8Array<ArrayBuffer> {
    return imagePage(
        'q 40 0 0 40 0 0 cm /Jpx Do Q q 32 0 0 32 60 60 cm /Jbig Do Q',
        '/Jpx 5 0 R /Jbig 6 0 R',
        [image(8, '/BitsPerComponent 8 /Filter /JPXDecode'), jpeg2000],
        [
            image(
                32,
                '/BitsPerComponent 1 /Filter /JBIG2Decode /DecodeParms << /JBIG2Globals 7 0 R >>',
            ),
            jbig2,
        ],
        ['', globals],
    )
}

/**
 * A black image whose transparency is a JPEG 2000 image. The page appears
 * without the decoder too, but looks wrong.
 */
export function maskFile(): Uint8Array<ArrayBuffer> {
    return imagePage(
        'q 40 0 0 40 0 0 cm /Black Do Q',
        '/Black 5 0 R',
        [image(1, '/BitsPerComponent 8 /SMask 6 0 R'), new Uint8Array(1)],
        [image(8, '/BitsPerComponent 8 /Filter /JPXDecode'), jpeg2000],
    )
}

type PdfObject = readonly [dictionary: string, stream?: Uint8Array]

/** One page of 100 × 100 points; the first of `images` is object 5. */
function imagePage(
    content: string,
    names: string,
    ...images: readonly PdfObject[]
): Uint8Array<ArrayBuffer> {
    const objects: readonly PdfObject[] = [
        ['/Type /Catalog /Pages 2 0 R'],
        ['/Type /Pages /Count 1 /Kids [3 0 R]'],
        [
            `/Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Contents 4 0 R /Resources << /XObject << ${names} >> >>`,
        ],
        ['', latin1.encode(content)],
        ...images,
    ]
    const parts: Uint8Array[] = []
    let length = 0
    function add(part: string | Uint8Array) {
        const bytes = typeof part === 'string' ? latin1.encode(part) : part
        parts.push(bytes)
        length += bytes.length
    }
    add('%PDF-1.7\n')
    const offsets = objects.map(([dictionary, stream], index) => {
        const offset = length
        add(`${index + 1} 0 obj\n<< ${dictionary}`)
        if (stream) {
            add(` /Length ${stream.length} >>\nstream\n`)
            add(stream)
            add('\nendstream')
        } else add(' >>')
        add('\nendobj\n')
        return offset
    })
    const start = length
    add(`xref\n0 ${objects.length + 1}\n0000000000 65535 f \n`)
    for (const offset of offsets)
        add(`${String(offset).padStart(10, '0')} 00000 n \n`)
    add(
        `trailer\n<< /Size ${objects.length + 1} /Root 1 0 R >>\nstartxref\n${start}\n%%EOF\n`,
    )
    const file = new Uint8Array(length)
    let position = 0
    for (const part of parts) {
        file.set(part, position)
        position += part.length
    }
    return file
}

/** What the page shows of both images at one pixel per point. */
export function shownImages({
    width,
    rgba,
}: {
    readonly width: number
    readonly rgba: Uint8ClampedArray
}): { readonly gray: number; readonly dots: number } {
    function at(x: number, y: number) {
        return rgba[(y * width + x) * 4]!
    }
    let dots = 0
    for (let y = 8; y < 40; y++)
        for (let x = 60; x < 92; x++) if (at(x, y) < 128) dots++
    return { gray: at(20, 80), dots }
}
