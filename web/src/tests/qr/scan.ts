// Reads QR codes back with a decoder that shares no code with the encoder.
import jsQR from 'jsqr'
import type { QrModules } from '../../qr/Types/qr.types.ts'
import { openPdf } from '../../viewer.ts'

/** The text of a code whose modules measure `pixels` pixels. */
export function scanModules(
    { size, dark }: QrModules,
    pixels = 3,
): string | undefined {
    const margin = 4 * pixels
    const width = size * pixels + 2 * margin
    const rgba = new Uint8ClampedArray(width * width * 4).fill(255)
    for (const [index, module] of dark.entries()) {
        if (module === 0) continue
        const left = margin + (index % size) * pixels
        const top = margin + Math.floor(index / size) * pixels
        for (let row = top; row < top + pixels; row++) {
            for (let column = left; column < left + pixels; column++) {
                const start = (row * width + column) * 4
                rgba.fill(0, start, start + 3)
            }
        }
    }
    return jsQR(rgba, width, width)?.data
}

/** The page of a PDF as pixels, with `scale` pixels per point. */
export async function pagePixels(
    pdf: Uint8Array,
    { page = 0, scale = 3 } = {},
) {
    const document = await openPdf(pdf)
    try {
        return await document.renderPage(page, { scale })
    } finally {
        document.close()
    }
}

/** The text of the QR code on a page that has one. */
export async function scanPage(
    pdf: Uint8Array,
    options?: { readonly page?: number; readonly scale?: number },
): Promise<string | undefined> {
    const { rgba, width, height } = await pagePixels(pdf, options)
    return jsQR(rgba, width, height)?.data
}
