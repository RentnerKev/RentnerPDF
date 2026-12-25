// PDFs and steps that the browser tests of the viewer share.
import { buffer } from 'node:stream/consumers'
import type { Locator, Page } from '@playwright/test'

// One synthetic AES-128 page with a red marker, created separately with qpdf.
export const protectedPage = Buffer.from(
    'JVBERi0xLjYKJb/3ov4KMSAwIG9iago8PCAvUGFnZXMgMiAwIFIgL1R5cGUgL0NhdGFsb2cgPj4KZW5kb2JqCjIgMCBvYmoKPDwgL0NvdW50IDEgL0tpZHMgWyAzIDAgUiBdIC9UeXBlIC9QYWdlcyA+PgplbmRvYmoKMyAwIG9iago8PCAvQ29udGVudHMgNCAwIFIgL01lZGlhQm94IFsgMCAwIDIyMCAxMDAgXSAvUGFyZW50IDIgMCBSIC9SZXNvdXJjZXMgPDwgL0ZvbnQgPDwgL0YxIDUgMCBSID4+ID4+IC9UeXBlIC9QYWdlID4+CmVuZG9iago0IDAgb2JqCjw8IC9MZW5ndGggMTEyIC9GaWx0ZXIgL0ZsYXRlRGVjb2RlID4+CnN0cmVhbQpO8PWHOYbqBJuRqBFnPmAUX6YriyE2QdzyZzeGsKenatlouXTZ661pzhwJ11INTTX4tGq9HywmECrkozby3Hx8RGeSN/lmes0z01HA8dYiLZz7X/grpVD+NUeTRQN28sakTfiP89c7x8uPgdn8fQNBCmVuZHN0cmVhbQplbmRvYmoKNSAwIG9iago8PCAvQmFzZUZvbnQgL0hlbHZldGljYSAvU3VidHlwZSAvVHlwZTEgL1R5cGUgL0ZvbnQgPj4KZW5kb2JqCjYgMCBvYmoKPDwgL0NGIDw8IC9TdGRDRiA8PCAvQXV0aEV2ZW50IC9Eb2NPcGVuIC9DRk0gL0FFU1YyIC9MZW5ndGggMTYgPj4gPj4gL0ZpbHRlciAvU3RhbmRhcmQgL0xlbmd0aCAxMjggL08gPDgyNDAyOGY2NTY2YWRlYzQyMGE0YWRlZmUwMTlkMWEwNjc1YjRlMDNhM2E1NDc0ODNhMzFjY2ZiNzM0YzM3ODc+IC9PRSA8PiAvUCAtMTAyOCAvUiA0IC9TdG1GIC9TdGRDRiAvU3RyRiAvU3RkQ0YgL1UgPGQ1NjU4MDAyZTU1OGJhNGExNzAyYmU3MjQ0OWE4M2FhMDAyMTQ0Njk5MGI5ZTQxMTQwNzFhNGQ5MTA0OTg0YzE+IC9VRSA8PiAvViA0ID4+CmVuZG9iagp4cmVmCjAgNwowMDAwMDAwMDAwIDY1NTM1IGYgCjAwMDAwMDAwMTUgMDAwMDAgbiAKMDAwMDAwMDA2NCAwMDAwMCBuIAowMDAwMDAwMTIzIDAwMDAwIG4gCjAwMDAwMDAyNTEgMDAwMDAgbiAKMDAwMDAwMDQzNSAwMDAwMCBuIAowMDAwMDAwNTA1IDAwMDAwIG4gCnRyYWlsZXIgPDwgL1Jvb3QgMSAwIFIgL1NpemUgNyAvSUQgWzwwNWQwODA1ZjRhZWYyN2NiMjRiNWZmM2U1ZWVmOWExYz48MDVkMDgwNWY0YWVmMjdjYjI0YjVmZjNlNWVlZjlhMWM+XSAvRW5jcnlwdCA2IDAgUiA+PgpzdGFydHhyZWYKODIxCiUlRU9GCg==',
    'base64',
)

/** Encrypted by PDFKit with an owner password and no user password. */
export const ownedPage = Buffer.from(
    'JVBERi0xLjMKJf////8KOSAwIG9iago8PAovUyAvVVJJCi9VUkkgKCtcZh1cYrmHtY2Qne7NEF75UHLN4hIabaVUUuALUSkKPj4KZW5kb2JqCjEwIDAgb2JqCjw8Ci9TdWJ0eXBlIC9MaW5rCi9BIDkgMCBSCi9UeXBlIC9Bbm5vdAovUmVjdCBbMjAgMTAgMTAwIDcwXQovQm9yZGVyIFswIDAgMF0KL0YgNAo+PgplbmRvYmoKOCAwIG9iago8PAovVHlwZSAvUGFnZQovUGFyZW50IDEgMCBSCi9NZWRpYUJveCBbMCAwIDEyMCA4MF0KL0NvbnRlbnRzIDYgMCBSCi9SZXNvdXJjZXMgNyAwIFIKL1VzZXJVbml0IDEKL0Fubm90cyBbMTAgMCBSXQo+PgplbmRvYmoKNyAwIG9iago8PAovUHJvY1NldCBbL1BERiAvVGV4dCAvSW1hZ2VCIC9JbWFnZUMgL0ltYWdlSV0KL0NvbG9yU3BhY2UgPDwKPj4KPj4KZW5kb2JqCjYgMCBvYmoKPDwKL0xlbmd0aCA1NgovRmlsdGVyIC9GbGF0ZURlY29kZQo+PgpzdHJlYW0KleLI5anE0tdT3fp5FIfysh9f2fy4IPvmXk3gGXLsi25FFHK5Pt1E037NVsJXDND7gSVKv8XKUvYKZW5kc3RyZWFtCmVuZG9iagoxMiAwIG9iagooE6jKZCuYKQplbmRvYmoKMTMgMCBvYmoKKA76ZcRTxykKZW5kb2JqCjE0IDAgb2JqCihvVyNccmzdxf3aHiGgMUm9GwApCmVuZG9iagoxMSAwIG9iago8PAovUHJvZHVjZXIgMTIgMCBSCi9DcmVhdG9yIDEzIDAgUgovQ3JlYXRpb25EYXRlIDE0IDAgUgo+PgplbmRvYmoKNCAwIG9iago8PAo+PgplbmRvYmoKMyAwIG9iago8PAovVHlwZSAvQ2F0YWxvZwovUGFnZXMgMSAwIFIKL05hbWVzIDIgMCBSCj4+CmVuZG9iagoxIDAgb2JqCjw8Ci9UeXBlIC9QYWdlcwovQ291bnQgMQovS2lkcyBbOCAwIFJdCj4+CmVuZG9iagoyIDAgb2JqCjw8Ci9EZXN0cyA8PAogIC9OYW1lcyBbCl0KPj4KPj4KZW5kb2JqCjUgMCBvYmoKPDwKL0ZpbHRlciAvU3RhbmRhcmQKL1YgMQovUiAyCi9PIDw3YWUyNDc1OTFmOTMxYTJiOGNlOGMwNzhhOWNjNGI5YTYzYjk1MDFhY2JiOTlmM2RhY2RjODFmYWU2Zjc1YTVjPgovVSA8YzEwMmYwOWJhM2MwZGY1NGE1OWNmYmY1YzhjNjNmMjljZjc1NzhkZGEwZGI5ZGZlYTUwZDEzMThmM2QyYmJiND4KL1AgLTY0Cj4+CmVuZG9iagp4cmVmCjAgMTUKMDAwMDAwMDAwMCA2NTUzNSBmIAowMDAwMDAwNzczIDAwMDAwIG4gCjAwMDAwMDA4MzAgMDAwMDAgbiAKMDAwMDAwMDcxMSAwMDAwMCBuIAowMDAwMDAwNjkwIDAwMDAwIG4gCjAwMDAwMDA4NzcgMDAwMDAgbiAKMDAwMDAwMDQwMCAwMDAwMCBuIAowMDAwMDAwMzE1IDAwMDAwIG4gCjAwMDAwMDAxODMgMDAwMDAgbiAKMDAwMDAwMDAxNSAwMDAwMCBuIAowMDAwMDAwMDgyIDAwMDAwIG4gCjAwMDAwMDA2MTQgMDAwMDAgbiAKMDAwMDAwMDUyNyAwMDAwMCBuIAowMDAwMDAwNTUyIDAwMDAwIG4gCjAwMDAwMDA1NzcgMDAwMDAgbiAKdHJhaWxlcgo8PAovU2l6ZSAxNQovUm9vdCAzIDAgUgovSW5mbyAxMSAwIFIKL0lEIFs8YTcwZGM2YTVjZTcwZjYxZTkyN2RmYTcyNmE3OGJjYzE+IDxhNzBkYzZhNWNlNzBmNjFlOTI3ZGZhNzI2YTc4YmNjMT5dCi9FbmNyeXB0IDUgMCBSCj4+CnN0YXJ0eHJlZgoxMDczCiUlRU9GCg==',
    'base64',
)

export function stream(data: string) {
    return `<< /Length ${data.length} >>\nstream\n${data}\nendstream`
}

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

export function canvas(page: Page, n: number) {
    return page.getByRole('img', { name: `Page ${n}`, exact: true })
}

/**
 * The pixels of a page canvas and the device pixels it covers, as
 * "width x height on width x height".
 */
export function canvasOnScreen(target: Locator): Promise<string> {
    return target.evaluate((element) => {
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
}

/** A canvas that the browser shows pixel for pixel, without resampling. */
export const pixelForPixel = /^(\d+x\d+) on \1$/
export function button(page: Page, name: string) {
    return page.getByRole('button', { name, exact: true })
}
export async function choose(page: Page, bytes: Buffer) {
    await page.getByLabel('PDF file').setInputFiles({
        name: 'source.pdf',
        mimeType: 'application/pdf',
        buffer: bytes,
    })
}
/** Picks an option from a select of the toolbar. */
export async function pick(page: Page, select: string, option: string) {
    await page.getByRole('combobox', { name: select, exact: true }).click()
    await page.getByRole('option', { name: option, exact: true }).click()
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
