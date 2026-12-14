import { buffer } from 'node:stream/consumers'
import { expect, test, type Page } from '@playwright/test'

// One synthetic AES-128 page with a red marker, created separately with qpdf.
const protectedPage = Buffer.from(
    'JVBERi0xLjYKJb/3ov4KMSAwIG9iago8PCAvUGFnZXMgMiAwIFIgL1R5cGUgL0NhdGFsb2cgPj4KZW5kb2JqCjIgMCBvYmoKPDwgL0NvdW50IDEgL0tpZHMgWyAzIDAgUiBdIC9UeXBlIC9QYWdlcyA+PgplbmRvYmoKMyAwIG9iago8PCAvQ29udGVudHMgNCAwIFIgL01lZGlhQm94IFsgMCAwIDIyMCAxMDAgXSAvUGFyZW50IDIgMCBSIC9SZXNvdXJjZXMgPDwgL0ZvbnQgPDwgL0YxIDUgMCBSID4+ID4+IC9UeXBlIC9QYWdlID4+CmVuZG9iago0IDAgb2JqCjw8IC9MZW5ndGggMTEyIC9GaWx0ZXIgL0ZsYXRlRGVjb2RlID4+CnN0cmVhbQpO8PWHOYbqBJuRqBFnPmAUX6YriyE2QdzyZzeGsKenatlouXTZ661pzhwJ11INTTX4tGq9HywmECrkozby3Hx8RGeSN/lmes0z01HA8dYiLZz7X/grpVD+NUeTRQN28sakTfiP89c7x8uPgdn8fQNBCmVuZHN0cmVhbQplbmRvYmoKNSAwIG9iago8PCAvQmFzZUZvbnQgL0hlbHZldGljYSAvU3VidHlwZSAvVHlwZTEgL1R5cGUgL0ZvbnQgPj4KZW5kb2JqCjYgMCBvYmoKPDwgL0NGIDw8IC9TdGRDRiA8PCAvQXV0aEV2ZW50IC9Eb2NPcGVuIC9DRk0gL0FFU1YyIC9MZW5ndGggMTYgPj4gPj4gL0ZpbHRlciAvU3RhbmRhcmQgL0xlbmd0aCAxMjggL08gPDgyNDAyOGY2NTY2YWRlYzQyMGE0YWRlZmUwMTlkMWEwNjc1YjRlMDNhM2E1NDc0ODNhMzFjY2ZiNzM0YzM3ODc+IC9PRSA8PiAvUCAtMTAyOCAvUiA0IC9TdG1GIC9TdGRDRiAvU3RyRiAvU3RkQ0YgL1UgPGQ1NjU4MDAyZTU1OGJhNGExNzAyYmU3MjQ0OWE4M2FhMDAyMTQ0Njk5MGI5ZTQxMTQwNzFhNGQ5MTA0OTg0YzE+IC9VRSA8PiAvViA0ID4+CmVuZG9iagp4cmVmCjAgNwowMDAwMDAwMDAwIDY1NTM1IGYgCjAwMDAwMDAwMTUgMDAwMDAgbiAKMDAwMDAwMDA2NCAwMDAwMCBuIAowMDAwMDAwMTIzIDAwMDAwIG4gCjAwMDAwMDAyNTEgMDAwMDAgbiAKMDAwMDAwMDQzNSAwMDAwMCBuIAowMDAwMDAwNTA1IDAwMDAwIG4gCnRyYWlsZXIgPDwgL1Jvb3QgMSAwIFIgL1NpemUgNyAvSUQgWzwwNWQwODA1ZjRhZWYyN2NiMjRiNWZmM2U1ZWVmOWExYz48MDVkMDgwNWY0YWVmMjdjYjI0YjVmZjNlNWVlZjlhMWM+XSAvRW5jcnlwdCA2IDAgUiA+PgpzdGFydHhyZWYKODIxCiUlRU9GCg==',
    'base64',
)

const stream = (data: string) =>
    `<< /Length ${data.length} >>\nstream\n${data}\nendstream`

function sample(padding = 0, compact = false): Buffer {
    return pdfFromObjects([
        '<< /Type /Catalog /Pages 2 0 R /Outlines 7 0 R /AcroForm << /Fields [9 0 R 10 0 R 11 0 R] >> >>',
        `<< /Type /Pages /Count 2 /Kids [3 0 R 4 0 R] /MediaBox [0 0 360 ${compact ? 420 : 720}] >>`,
        `<< /Type /Page /Parent 2 0 R /Resources << >> /Contents 5 0 R /Annots [9 0 R 10 0 R 11 0 R] ${compact ? '/MediaBox [0 0 360 140]' : ''} >>`,
        '<< /Type /Page /Parent 2 0 R /Resources << >> /Contents 6 0 R >>',
        stream('0 0 1 rg 0 700 360 20 re f'),
        stream(' '.repeat(padding) + '1 0 0 rg 0 700 360 20 re f'),
        '<< /Type /Outlines /First 8 0 R /Last 8 0 R /Count 1 >>',
        `<< /Title (Second chapter) /Parent 7 0 R /Dest [4 0 R ${compact ? '/FitH 80' : '/Fit'}] >>`,
        '<< /Type /Annot /Subtype /Widget /F 4 /FT /Tx /Rect [20 620 280 650] /T (contact) /TU (Contact) /V (Before) /MaxLen 40 >>',
        '<< /Type /Annot /Subtype /Widget /F 4 /FT /Btn /Rect [20 580 40 600] /T (agree) /TU (Agree) /V /Off /AS /Off >>',
        '<< /Type /Annot /Subtype /Widget /F 4 /FT /Ch /Ff 131072 /Rect [20 530 240 560] /T (size) /TU (Size) /Opt [(Small) (Large)] /V (Small) >>',
    ])
}

function sampleWithManyBookmarks(): Buffer {
    const pageCount = 12
    const bookmarkCount = 40
    const children = Array.from(
        { length: pageCount },
        (_, index) => `${index + 5} 0 R`,
    )
    const firstBookmark = pageCount + 5
    return pdfFromObjects([
        '<< /Type /Catalog /Pages 2 0 R /Outlines 3 0 R >>',
        `<< /Type /Pages /Count ${pageCount} /Kids [${children.join(' ')}] /MediaBox [0 0 360 720] >>`,
        `<< /Type /Outlines /First ${firstBookmark} 0 R /Last ${firstBookmark + bookmarkCount - 1} 0 R /Count ${bookmarkCount} >>`,
        stream('0 0 1 rg 0 700 360 20 re f'),
        ...children.map(
            () =>
                '<< /Type /Page /Parent 2 0 R /Resources << >> /Contents 4 0 R >>',
        ),
        ...Array.from({ length: bookmarkCount }, (_, index) => {
            const next =
                index + 1 < bookmarkCount
                    ? `/Next ${firstBookmark + index + 1} 0 R`
                    : ''
            return `<< /Title (Chapter ${index + 1}) /Parent 3 0 R /Dest [5 0 R /Fit] ${next} >>`
        }),
    ])
}

function sampleWithHorizontalDestination(): Buffer {
    return pdfFromObjects([
        '<< /Type /Catalog /Pages 2 0 R /Outlines 9 0 R >>',
        '<< /Type /Pages /Count 2 /Kids [3 0 R 4 0 R] >>',
        '<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 400] /Resources << >> /Contents 5 0 R /Annots [7 0 R] >>',
        '<< /Type /Page /Parent 2 0 R /MediaBox [0 0 1200 1000] /Resources << >> /Contents 6 0 R /Annots [8 0 R] >>',
        stream('0 0 1 rg 40 270 140 40 re f'),
        stream('1 0 0 rg 940 140 20 20 re f'),
        '<< /Type /Annot /Subtype /Link /Rect [40 270 180 310] /Dest [4 0 R /XYZ 950 150 null] >>',
        '<< /Type /Annot /Subtype /Link /Rect [940 140 960 160] /Dest [3 0 R /Fit] >>',
        '<< /Type /Outlines /First 10 0 R /Last 10 0 R /Count 1 >>',
        '<< /Title (Destination) /Parent 9 0 R /Dest [4 0 R /XYZ 950 150 null] >>',
    ])
}

function pdfFromObjects(objects: readonly string[]): Buffer {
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

const canvas = (page: Page, n: number) =>
    page.getByRole('img', { name: `Page ${n}`, exact: true })
const button = (page: Page, name: string) =>
    page.getByRole('button', { name, exact: true })
const choose = async (page: Page, bytes: Buffer) => {
    await page.getByLabel('PDF file').setInputFiles({
        name: 'source.pdf',
        mimeType: 'application/pdf',
        buffer: bytes,
    })
}
async function download(page: Page) {
    const [file] = await Promise.all([
        page.waitForEvent('download'),
        button(page, 'Download PDF').click(),
    ])
    return buffer(await file.createReadStream())
}
test.beforeEach(async ({ page }) => {
    await page.goto('/viewer.html?mode=sources&features')
    await expect(page.getByLabel('PDF file')).toBeVisible()
})

test('loads virtual thumbnails, follows bookmarks and preserves pages in a dark spread', async ({
    page,
}) => {
    await choose(page, sample())
    await expect(canvas(page, 1)).toBeInViewport()
    await button(page, 'Toggle sidebar').click()
    await expect(page.getByLabel('PDF sidebar')).toHaveClass(/custom-sidebar/)
    const thumb = button(page, 'Go to page 2')
    await expect
        .poll(() =>
            thumb
                .locator('canvas')
                .evaluate((element) => (element as HTMLCanvasElement).width),
        )
        .toBeGreaterThan(0)
    await thumb.click()
    await expect(page.getByLabel('Page number')).toHaveValue('2')
    await button(page, 'Go to page 1').click()
    await button(page, 'Outline').click()
    await button(page, 'Second chapter').click()
    await expect(page.getByLabel('Page number')).toHaveValue('2')
    await button(page, 'Toggle sidebar').click()
    await page.getByLabel('Theme', { exact: true }).selectOption('dark')
    await expect(page.getByLabel('PDF viewer')).toHaveAttribute(
        'data-pdf-theme',
        'dark',
    )
    await page.getByLabel('Page layout').selectOption('spread')
    await expect(canvas(page, 1)).toBeInViewport()
    await expect(canvas(page, 2)).toBeInViewport()
    const first = await canvas(page, 1).boundingBox()
    const second = await canvas(page, 2).boundingBox()
    expect(first?.y).toEqual(second?.y)
    expect(first!.x + first!.width).toBeLessThan(second!.x)
})

async function resizePdfViewport(page: Page, width: number) {
    const pane = page.getByRole('region', { name: 'PDF pages' })
    await pane.evaluate((element, clientWidth) => {
        const viewer = element.closest<HTMLElement>('[data-rentnerpdf-viewer]')!
        const gutter =
            element.getBoundingClientRect().width - element.clientWidth
        viewer.style.width = `${clientWidth + gutter}px`
    }, width)
    await expect
        .poll(() => pane.evaluate((element) => element.clientWidth))
        .toBe(width)
    return pane
}

test('reveals spread pages when navigation starts with only an edge visible', async ({
    page,
}) => {
    await choose(
        page,
        pdfFromObjects([
            '<< /Type /Catalog /Pages 2 0 R >>',
            '<< /Type /Pages /Count 2 /Kids [3 0 R 4 0 R] /MediaBox [0 0 600 800] >>',
            '<< /Type /Page /Parent 2 0 R /Resources << >> /Contents 5 0 R >>',
            '<< /Type /Page /Parent 2 0 R /Resources << >> /Contents 5 0 R >>',
            stream('0 0 1 rg 0 780 600 20 re f'),
        ]),
    )
    await expect(canvas(page, 1)).toBeInViewport()
    const pane = await resizePdfViewport(page, 645)
    await expect(page.getByLabel('Zoom level')).toHaveText('100%')
    await button(page, 'Zoom in').click()
    await button(page, 'Zoom out').click()
    await page.getByLabel('Page layout').selectOption('spread')
    await expect(page.getByLabel('Zoom level')).toHaveText('100%')
    await pane.evaluate((element) => {
        element.scrollLeft = 0
    })
    await expect(canvas(page, 2)).toBeInViewport()
    await expect(canvas(page, 2)).not.toBeInViewport({ ratio: 0.1 })

    await button(page, 'Next page').click()
    await expect(page.getByLabel('Page number')).toHaveValue('2')
    await expect(canvas(page, 2)).toBeInViewport({ ratio: 0.4 })
    await expect(canvas(page, 1)).not.toBeInViewport({ ratio: 0.1 })

    await button(page, 'Previous page').click()
    await expect(page.getByLabel('Page number')).toHaveValue('1')
    await expect(canvas(page, 1)).toBeInViewport({ ratio: 0.4 })
})

test('jumps to both coordinates of an internal link on a wide page', async ({
    page,
}) => {
    await choose(page, sampleWithHorizontalDestination())
    await expect(canvas(page, 1)).toBeInViewport()
    await resizePdfViewport(page, 500)
    await page.getByRole('link', { name: 'Go to page 2' }).click()
    await expect(
        page.getByRole('link', { name: 'Go to page 1' }),
    ).toBeInViewport({ ratio: 0.9 })
})

test('rotates both coordinates of a bookmark before jumping to its destination', async ({
    page,
}) => {
    await choose(page, sampleWithHorizontalDestination())
    await expect(canvas(page, 1)).toBeInViewport()
    await resizePdfViewport(page, 500)
    await button(page, 'Rotate clockwise').click()
    await button(page, 'Toggle sidebar').click()
    await button(page, 'Outline').click()
    await button(page, 'Destination').click()
    await expect(
        page.getByRole('link', { name: 'Go to page 1' }),
    ).toBeInViewport({ ratio: 0.9 })
})

test('keeps both spread pages mounted when a bookmark cannot scroll them', async ({
    page,
}) => {
    await choose(page, sample(0, true))
    await page.getByLabel('Page layout').selectOption('spread')
    await button(page, 'Toggle sidebar').click()
    await button(page, 'Outline').click()
    const pane = page.getByRole('region', { name: 'PDF pages' })
    await expect(canvas(page, 1)).toBeInViewport()
    await expect(canvas(page, 2)).toBeInViewport()
    expect(await pane.evaluate((element) => element.scrollHeight)).toBe(
        await pane.evaluate((element) => element.clientHeight),
    )
    await button(page, 'Second chapter').click()
    await expect(page.getByLabel('Page number')).toHaveValue('2')
    await expect(canvas(page, 1)).toBeInViewport()
    await expect(canvas(page, 2)).toBeInViewport()
})

test('opens the outline at the top after scrolling page thumbnails', async ({
    page,
}) => {
    await choose(page, sampleWithManyBookmarks())
    await expect(canvas(page, 1)).toBeInViewport()
    await button(page, 'Toggle sidebar').click()
    await button(page, 'Outline').click()
    await expect(button(page, 'Chapter 40')).toBeAttached()
    await button(page, 'Thumbnails').click()
    const pane = page.getByRole('region', { name: 'PDF pages' })
    await pane.press('End')
    await expect(button(page, 'Go to page 12')).toBeInViewport()
    await button(page, 'Outline').click()
    await expect(button(page, 'Chapter 1')).toBeInViewport()
})

test('keeps pages mounted after scrolling within a row and resizing the viewer', async ({
    page,
}) => {
    await choose(page, sample())
    await expect(canvas(page, 1)).toBeInViewport()
    const pane = page.getByRole('region', { name: 'PDF pages' })
    await pane.evaluate((element) => {
        const first = element.querySelector<HTMLElement>(
            '[data-page-number="1"]',
        )!
        element.scrollTop =
            first.offsetTop + first.offsetHeight + 30 - element.clientHeight
    })
    await expect(canvas(page, 2)).toBeInViewport()
    await pane.evaluate(async (element) => {
        await new Promise<void>((resolve) => {
            element.addEventListener('scroll', () => resolve(), { once: true })
            element.scrollTop += 20
        })
        const viewer = element.closest<HTMLElement>('[data-rentnerpdf-viewer]')!
        viewer.style.height = `${viewer.offsetHeight - 20}px`
        // ResizeObserver schedules its viewport measurement in an animation frame.
        await new Promise<void>((resolve) => {
            requestAnimationFrame(() => {
                requestAnimationFrame(() => resolve())
            })
        })
    })
    await expect(canvas(page, 2)).toBeInViewport()
})

test('persists edited fields through page virtualization and a PDF download', async ({
    page,
}) => {
    await choose(page, sample())
    const contact = page.getByLabel('Contact')
    const agree = page.getByLabel('Agree')
    const size = page.getByLabel('Size', { exact: true })
    await expect(contact).toHaveClass(/custom-text/)
    await expect(contact).toHaveValue('Before')
    await contact.fill('Müller')
    await agree.check()
    await size.selectOption('Large')
    expect(await page.evaluate(() => window.viewerChanges)).toMatchObject({
        contact: 'Müller',
        agree: 'Yes',
        size: 'Large',
    })
    await button(page, 'Next page').click()
    await expect(canvas(page, 2)).toBeInViewport()
    await button(page, 'Previous page').click()
    await expect(contact).toHaveValue('Müller')
    const saved = await download(page)
    await choose(page, sample())
    await expect(contact).toHaveValue('Before')
    await choose(page, saved)
    await expect(contact).toHaveValue('Müller')
    await expect(agree).toBeChecked()
    await expect(size).toHaveValue('Large')
})

test('retries locally after a wrong password and downloads only encrypted bytes', async ({
    page,
}) => {
    let requests = 0
    await page.route('**/protected.pdf', (route) => {
        requests++
        return route.fulfill({
            body: protectedPage,
            contentType: 'application/pdf',
        })
    })
    await page.evaluate(() => window.openViewerSource('/protected.pdf'))
    const password = page.getByLabel('PDF password')
    await expect(password).toHaveAttribute('type', 'password')
    await expect(password).toHaveClass(/custom-password/)
    await password.fill('wrong')
    await password.dispatchEvent('keydown', { key: 'Enter', isComposing: true })
    await expect(password).toHaveValue('wrong')
    await password.press('Enter')
    await expect(page.getByRole('alert')).toContainText('Incorrect password')
    await expect(password).toHaveValue('')
    await password.fill('viewer-test')
    await button(page, 'Unlock PDF').click()
    await expect(canvas(page, 1)).toBeVisible()
    expect(await download(page)).toEqual(protectedPage)
    expect(requests).toBe(1)
})

test('paints from the first and last ranges before loading a distant content stream', async ({
    page,
}) => {
    const pdf = sample(1500000)
    let transferred = 0
    let release!: () => void
    const gate = new Promise<void>((resolve) => {
        release = resolve
    })
    await page.route('**/partial.pdf', async (route) => {
        const match = /^bytes=(\d+)-(\d+)$/.exec(
            route.request().headers().range ?? '',
        )
        if (!match) return route.abort()
        const start = Number(match[1])
        const end = Number(match[2])
        if (start !== 0) await gate
        transferred += end - start + 1
        await route.fulfill({
            status: 206,
            contentType: 'application/pdf',
            headers: {
                ETag: '"1"',
                'Content-Range': `bytes ${start}-${end}/${pdf.length}`,
            },
            body: pdf.subarray(start, end + 1),
        })
    })
    try {
        await page.evaluate(() => window.openViewerSource('/partial.pdf'))
        const progress = page.getByRole('progressbar', {
            name: 'PDF loading progress',
        })
        await expect(progress).toHaveAttribute('value', '262144')
        await expect(progress).toHaveAttribute('max', String(pdf.length))
    } finally {
        release()
    }
    await expect(canvas(page, 1)).toBeInViewport()
    expect(transferred).toBe(512 * 1024)
    expect(await page.evaluate(() => window.viewerProgress)).toEqual({
        loaded: transferred,
        total: pdf.length,
    })
    await button(page, 'Next page').click()
    await expect(canvas(page, 2)).toBeInViewport()
    expect(
        await canvas(page, 2).evaluate((element) =>
            Array.from(
                (element as HTMLCanvasElement)
                    .getContext('2d')!
                    .getImageData(5, 5, 1, 1).data,
            ),
        ),
    ).toEqual([255, 0, 0, 255])
    expect(transferred).toBe(pdf.length)
    expect((await download(page)).equals(pdf)).toBe(true)
    expect(transferred).toBe(pdf.length)

    // Request a file while the second page is still remote. Reopening the
    // partial source must not expose the worker's compact index as a file.
    await choose(page, sample())
    await expect(canvas(page, 1)).toBeInViewport()
    transferred = 0
    await page.evaluate(() => window.openViewerSource('/partial.pdf'))
    await expect.poll(() => transferred).toBe(512 * 1024)
    await expect(canvas(page, 1)).toBeInViewport()
    expect((await download(page)).equals(pdf)).toBe(true)
    expect(transferred).toBe(pdf.length)
    await button(page, 'Next page').click()
    await expect(canvas(page, 2)).toBeInViewport()

    // Saving edits must append to the complete file, even when only the
    // initial ranges have been read by the worker.
    await choose(page, sample())
    await expect(canvas(page, 1)).toBeInViewport()
    transferred = 0
    await page.evaluate(() => window.openViewerSource('/partial.pdf'))
    await expect.poll(() => transferred).toBe(512 * 1024)
    const contact = page.getByLabel('Contact')
    await contact.fill('Müller')
    expect(transferred).toBe(512 * 1024)
    const edited = await download(page)
    expect(transferred).toBe(pdf.length)
    expect(edited.subarray(0, pdf.length).equals(pdf)).toBe(true)
    await choose(page, sample())
    await expect(contact).toHaveValue('Before')
    await choose(page, edited)
    await expect(contact).toHaveValue('Müller')
    await button(page, 'Next page').click()
    await expect(canvas(page, 2)).toBeInViewport()
})

test('reports password states, cancels a prompt and accepts an application password', async ({
    page,
}) => {
    const result = await page.evaluate(async (data) => {
        const pdf = new Uint8Array(data)
        // oxlint-disable-next-line unicorn/consistent-function-scoping -- This closure runs in the browser via Playwright.
        const code = (error: unknown) =>
            error instanceof Error && 'code' in error
                ? String(error.code)
                : 'unexpected'
        const controller = new AbortController()
        const lock = window.openViewerCore(pdf).catch(code)
        const wrong = window
            .openViewerCore(pdf, { password: 'wrong' })
            .catch(code)
        const pending = window
            .openViewerCore(pdf, {
                signal: controller.signal,
                onPassword() {
                    controller.abort()
                    return new Promise<string>(() => {})
                },
            })
            .catch(code)
        const unlocked = await window.openViewerCore(pdf, {
            password: 'viewer-test',
        })
        try {
            const [required, incorrect, aborted] = await Promise.all([
                lock,
                wrong,
                pending,
            ])
            const exportDenied = await unlocked
                .getPdfBlob({ formValues: { name: 'Pat' } })
                .then(
                    () => false,
                    () => true,
                )
            return {
                required,
                incorrect,
                aborted,
                encrypted: unlocked.isEncrypted,
                exportDenied,
            }
        } finally {
            unlocked.close()
        }
    }, Array.from(protectedPage))
    expect(result).toEqual({
        required: 'PASSWORD_REQUIRED',
        incorrect: 'INCORRECT_PASSWORD',
        aborted: 'ABORTED',
        encrypted: true,
        exportDenied: true,
    })
})
