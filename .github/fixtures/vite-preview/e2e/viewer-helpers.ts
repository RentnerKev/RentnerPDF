// PDFs and steps that the browser tests of the viewer share.
import { buffer } from 'node:stream/consumers'
import type { Locator, Page } from '@playwright/test'

// One synthetic AES-128 page with a red marker, created separately with qpdf.
export const protectedPage = Buffer.from(
    'JVBERi0xLjYKJb/3ov4KMSAwIG9iago8PCAvUGFnZXMgMiAwIFIgL1R5cGUgL0NhdGFsb2cgPj4KZW5kb2JqCjIgMCBvYmoKPDwgL0NvdW50IDEgL0tpZHMgWyAzIDAgUiBdIC9UeXBlIC9QYWdlcyA+PgplbmRvYmoKMyAwIG9iago8PCAvQ29udGVudHMgNCAwIFIgL01lZGlhQm94IFsgMCAwIDIyMCAxMDAgXSAvUGFyZW50IDIgMCBSIC9SZXNvdXJjZXMgPDwgL0ZvbnQgPDwgL0YxIDUgMCBSID4+ID4+IC9UeXBlIC9QYWdlID4+CmVuZG9iago0IDAgb2JqCjw8IC9MZW5ndGggMTEyIC9GaWx0ZXIgL0ZsYXRlRGVjb2RlID4+CnN0cmVhbQpO8PWHOYbqBJuRqBFnPmAUX6YriyE2QdzyZzeGsKenatlouXTZ661pzhwJ11INTTX4tGq9HywmECrkozby3Hx8RGeSN/lmes0z01HA8dYiLZz7X/grpVD+NUeTRQN28sakTfiP89c7x8uPgdn8fQNBCmVuZHN0cmVhbQplbmRvYmoKNSAwIG9iago8PCAvQmFzZUZvbnQgL0hlbHZldGljYSAvU3VidHlwZSAvVHlwZTEgL1R5cGUgL0ZvbnQgPj4KZW5kb2JqCjYgMCBvYmoKPDwgL0NGIDw8IC9TdGRDRiA8PCAvQXV0aEV2ZW50IC9Eb2NPcGVuIC9DRk0gL0FFU1YyIC9MZW5ndGggMTYgPj4gPj4gL0ZpbHRlciAvU3RhbmRhcmQgL0xlbmd0aCAxMjggL08gPDgyNDAyOGY2NTY2YWRlYzQyMGE0YWRlZmUwMTlkMWEwNjc1YjRlMDNhM2E1NDc0ODNhMzFjY2ZiNzM0YzM3ODc+IC9PRSA8PiAvUCAtMTAyOCAvUiA0IC9TdG1GIC9TdGRDRiAvU3RyRiAvU3RkQ0YgL1UgPGQ1NjU4MDAyZTU1OGJhNGExNzAyYmU3MjQ0OWE4M2FhMDAyMTQ0Njk5MGI5ZTQxMTQwNzFhNGQ5MTA0OTg0YzE+IC9VRSA8PiAvViA0ID4+CmVuZG9iagp4cmVmCjAgNwowMDAwMDAwMDAwIDY1NTM1IGYgCjAwMDAwMDAwMTUgMDAwMDAgbiAKMDAwMDAwMDA2NCAwMDAwMCBuIAowMDAwMDAwMTIzIDAwMDAwIG4gCjAwMDAwMDAyNTEgMDAwMDAgbiAKMDAwMDAwMDQzNSAwMDAwMCBuIAowMDAwMDAwNTA1IDAwMDAwIG4gCnRyYWlsZXIgPDwgL1Jvb3QgMSAwIFIgL1NpemUgNyAvSUQgWzwwNWQwODA1ZjRhZWYyN2NiMjRiNWZmM2U1ZWVmOWExYz48MDVkMDgwNWY0YWVmMjdjYjI0YjVmZjNlNWVlZjlhMWM+XSAvRW5jcnlwdCA2IDAgUiA+PgpzdGFydHhyZWYKODIxCiUlRU9GCg==',
    'base64',
)

export const stream = (data: string) =>
    `<< /Length ${data.length} >>\nstream\n${data}\nendstream`

export function pdfFromObjects(objects: readonly string[]): Buffer {
    let pdf = '%PDF-1.7\n'
    const rows = ['0000000000 65535 f \n']
    for (const [index, object] of objects.entries()) {
        rows.push(String(pdf.length).padStart(10, '0') + ' 00000 n \n')
        pdf += `${index + 1} 0 obj\n${object}\nendobj\n`
    }
    const offset = pdf.length
    pdf += `xref\n0 ${rows.length}\n${rows.join('')}trailer\n<< /Size ${rows.length} /Root 1 0 R >>\nstartxref\n${offset}\n%%EOF\n`
    return Buffer.from(pdf)
}

export const canvas = (page: Page, n: number) =>
    page.getByRole('img', { name: `Page ${n}`, exact: true })

/**
 * The pixels of a page canvas and the device pixels it covers, as
 * "width x height on width x height".
 */
export const canvasOnScreen = (target: Locator): Promise<string> =>
    target.evaluate((element) => {
        const { width, height } = element as HTMLCanvasElement
        const box = element.getBoundingClientRect()
        const sides: [css: number, pixels: number][] = [
            [box.width, width],
            [box.height, height],
        ]
        const screen = sides.map(([css, pixels]) => {
            const length = css * devicePixelRatio
            // Browsers keep lengths in fractions of a pixel (1/64, 1/60).
            return Math.abs(length - pixels) < 0.05
                ? String(pixels)
                : length.toFixed(2)
        })
        return `${width}x${height} on ${screen.join('x')}`
    })

/** A canvas that the browser shows pixel for pixel, without resampling. */
export const pixelForPixel = /^(\d+x\d+) on \1$/
export const button = (page: Page, name: string) =>
    page.getByRole('button', { name, exact: true })
export const choose = async (page: Page, bytes: Buffer) => {
    await page.getByLabel('PDF file').setInputFiles({
        name: 'source.pdf',
        mimeType: 'application/pdf',
        buffer: bytes,
    })
}
export async function download(page: Page, name = 'Download PDF') {
    const [file] = await Promise.all([
        page.waitForEvent('download'),
        button(page, name).click(),
    ])
    return buffer(await file.createReadStream())
}

/** Every byte value, which no change of encoding or line ends survives. */
export const embeddedBytes = Buffer.from(
    Array.from({ length: 512 }, (_, index) => index % 256),
)
/** The file as invoices often embed it: Base64 in indented lines. */
export const embeddedText = embeddedBytes
    .toString('base64')
    .replace(/.{76}/g, '$&\n    ')

/** Saves a file through a button: its suggested name and its bytes. */
export async function saveFile(page: Page, save: () => Promise<void>) {
    const [file] = await Promise.all([page.waitForEvent('download'), save()])
    return {
        name: file.suggestedFilename(),
        bytes: await buffer(await file.createReadStream()),
    }
}
