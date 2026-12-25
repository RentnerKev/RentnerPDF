import { expect, type Page, type Request, test } from '@playwright/test'
import {
    button,
    choose,
    download,
    pdfFromObjects,
    stream,
} from './viewer-helpers.ts'

function pageCanvas(page: Page, number: number) {
    return page.getByRole('img', { name: `Page ${number}`, exact: true })
}

async function expectRevision(page: Page, revision: number) {
    await page.waitForFunction((expected) => {
        const canvas = document.querySelector<HTMLCanvasElement>(
            'canvas[aria-label="Page 1"]',
        )
        return canvas !== null && window.hasRevision(canvas, expected)
    }, revision)
    await expect(pageCanvas(page, 1)).toBeInViewport()
}

async function openSourceFixture(page: Page) {
    await page.goto('/viewer.html?mode=sources')
    await expect(page.getByLabel('PDF file')).toBeVisible()
}

async function invoiceBytes(page: Page, revision: number): Promise<Buffer> {
    return Buffer.from(
        await page.evaluate(
            async (index) => Array.from(await window.createViewerBytes(index)),
            revision,
        ),
    )
}

async function serveInvoice(page: Page, path: string, revision: number) {
    const body = await invoiceBytes(page, revision)
    await page.route(`**${path}`, (route) =>
        route.fulfill({ contentType: 'application/pdf', body }),
    )
}

async function openBlob(page: Page, revision: number) {
    await page.evaluate(async (index) => {
        const bytes = await window.createViewerBytes(index)
        window.openViewerSource(new Blob([bytes], { type: 'application/pdf' }))
    }, revision)
}

test('opens direct layout with a loading state then displays the first page', async ({
    page,
}) => {
    let releaseAsset: (() => void) | undefined
    const asset = new Promise<void>((resolve) => {
        releaseAsset = resolve
    })
    const filename = /\/[^/?]*rentnerpdf_viewer_layout[^/?]*\.wasm(?:\?.*)?$/
    await page.context().route(filename, async (route) => {
        await asset
        await route.continue()
    })
    try {
        await Promise.all([
            page.context().waitForEvent('request', {
                predicate: (request) => filename.test(request.url()),
            }),
            page.goto('/viewer.html?mode=document', {
                waitUntil: 'domcontentloaded',
            }),
        ])
        await expect(page.getByText('Opening PDF…')).toBeVisible()
    } finally {
        releaseAsset?.()
    }
    await expectRevision(page, 0)
    await expect(page.getByRole('button', { name: 'Next page' })).toBeDisabled()
})

test('starts the PDF engine while the URL is pending and reuses each viewer module', async ({
    page,
}) => {
    await openSourceFixture(page)
    const body = await invoiceBytes(page, 0)
    const path = '/viewer-sources/pending.pdf'
    const assets: string[] = []
    const context = page.context()
    const engine = /\/rentnerpdf_viewer(?:_layout)?-[\w-]+\.wasm$/
    context.on('request', (request) => {
        const name = new URL(request.url()).pathname
        if (engine.test(name))
            assets.push(name.includes('_layout-') ? 'layout' : 'pdf')
    })

    let release: (() => void) | undefined
    const pending = new Promise<void>((resolve) => {
        release = resolve
    })
    await page.route('**' + path, async (route) => {
        await pending
        await route.fulfill({ contentType: 'application/pdf', body })
    })
    try {
        await Promise.all([
            page.waitForRequest('**' + path),
            page.evaluate((url) => window.openViewerSource(url), path),
        ])
        await expect.poll(() => assets).toEqual(['pdf'])
    } finally {
        release?.()
    }
    await expectRevision(page, 0)
    expect(assets).toEqual(['pdf'])

    function openLayout() {
        return page.evaluate(() =>
            window.openViewerSource({
                document: {
                    pages: [
                        { children: [{ t: 'text', text: 'Direct layout' }] },
                    ],
                },
            }),
        )
    }
    const text = page.locator('[data-text-layer]').getByText('Direct layout')
    await openLayout()
    await expect(text).toBeVisible()
    await openBlob(page, 1)
    await expectRevision(page, 1)
    await openLayout()
    await expect(text).toBeVisible()
    expect(assets).toEqual(['pdf', 'layout'])
})

test('takes over the worker, the engine and the file of a preload', async ({
    page,
}) => {
    await openSourceFixture(page)
    const body = await invoiceBytes(page, 0)
    const path = '/viewer-sources/preloaded.pdf'
    const requests: string[] = []
    page.context().on('request', (request) => {
        const { pathname } = new URL(request.url())
        if (pathname === path) requests.push('pdf')
        else if (/\/rentnerpdf_viewer-[\w-]+\.wasm$/.test(pathname))
            requests.push('engine')
    })
    const workers: string[] = []
    page.on('worker', (worker) => workers.push(worker.url()))
    await page.route('**' + path, (route) =>
        route.fulfill({ contentType: 'application/pdf', body }),
    )
    await Promise.all([
        page.waitForEvent('worker'),
        page.waitForResponse('**' + path),
        page.evaluate((url) => window.preloadPdfViewer(url), path),
    ])
    await expect.poll(() => requests.toSorted()).toEqual(['engine', 'pdf'])
    await page.evaluate((url) => window.openViewerSource(url), path)
    await expectRevision(page, 0)
    expect(requests.toSorted()).toEqual(['engine', 'pdf'])
    expect(workers).toHaveLength(1)
})

test('uses the engine that a hint of the page has loaded', async ({ page }) => {
    await openSourceFixture(page)
    const body = await invoiceBytes(page, 0)
    const engines: string[] = []
    page.context().on('request', (request) => {
        const { pathname } = new URL(request.url())
        if (/\/rentnerpdf_viewer-[\w-]+\.wasm$/.test(pathname))
            engines.push(pathname)
    })
    // What a server or an HTML file puts in the head of the page.
    await page.evaluate(
        () =>
            new Promise((resolve, reject) => {
                const hint = document.createElement('link')
                hint.rel = 'preload'
                hint.as = 'fetch'
                hint.type = 'application/wasm'
                hint.crossOrigin = 'anonymous'
                hint.href = window.viewerEngineUrl
                hint.addEventListener('load', resolve)
                hint.addEventListener('error', reject)
                document.head.append(hint)
            }),
    )
    expect(engines).toHaveLength(1)
    await page.route('**/files/7', (route) =>
        route.fulfill({ contentType: 'application/pdf', body }),
    )
    await page.evaluate(() => window.openViewerSource('/files/7'))
    await expectRevision(page, 0)
    expect(engines).toHaveLength(1)
})

function hexStream(dictionary: string, digits: string) {
    return `<< ${dictionary} /Length ${digits.length + 1} >>\nstream\n${digits}>\nendstream`
}

test('loads the image decoders and the writer once a PDF needs them', async ({
    page,
}) => {
    await openSourceFixture(page)
    const modules: string[] = []
    page.context().on('request', (request) => {
        const name = /\/rentnerpdf_viewer_(\w+?)-[\w-]+\.wasm$/.exec(
            new URL(request.url()).pathname,
        )?.[1]
        if (name !== undefined) modules.push(name)
    })
    // A gray JPEG 2000 image at the lower left, and a JBIG2 image whose
    // black page lies at the upper right.
    const scan = pdfFromObjects([
        '<< /Type /Catalog /Pages 2 0 R >>',
        '<< /Type /Pages /Count 1 /Kids [3 0 R] >>',
        '<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Resources << /XObject << /Jpx 5 0 R /Jbig 6 0 R >> >> /Contents 4 0 R >>',
        stream(
            'q 80 0 0 80 0 0 cm /Jpx Do Q q 80 0 0 80 120 120 cm /Jbig Do Q',
        ),
        hexStream(
            '/Type /XObject /Subtype /Image /Width 8 /Height 8 /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter [/ASCIIHexDecode /JPXDecode]',
            'ff4fff510029000000000008000000080000000000000000000000080000000800000000000000000001070101ff52000c00000001000004040001ff5c00044040ff90000a00000000000e0001ff93ffd9',
        ),
        hexStream(
            '/Type /XObject /Subtype /Image /Width 32 /Height 32 /ColorSpace /DeviceGray /BitsPerComponent 1 /Filter [/ASCIIHexDecode /JBIG2Decode]',
            '000000003000010000001300000020000000200000000000000000040000',
        ),
    ])
    await choose(page, scan)
    function colors() {
        return pageCanvas(page, 1).evaluate((element) => {
            const { width, height } = element as HTMLCanvasElement
            const context = (element as HTMLCanvasElement).getContext('2d')
            return [
                [0.2, 0.8],
                [0.8, 0.2],
                [0.2, 0.2],
            ].map(
                ([x, y]) =>
                    context?.getImageData(
                        Math.floor(width * x!),
                        Math.floor(height * y!),
                        1,
                        1,
                    ).data[0],
            )
        })
    }
    await expect.poll(colors).toEqual([128, 0, 255])
    expect(modules).toEqual(['images'])

    const saved = await page.evaluate(
        async (data) => {
            const opened = await window.openViewerCore(new Uint8Array(data))
            try {
                const annotations = [
                    {
                        type: 'comment',
                        pageIndex: 0,
                        x: 90,
                        y: 90,
                        text: 'Scan',
                    },
                ] as const
                const [first, second] = [
                    await opened.getPdfBlob({ annotations }),
                    await opened.getPdfBlob({ annotations }),
                ]
                return [first.size, second.size]
            } finally {
                opened.close()
            }
        },
        [...scan],
    )
    expect(saved[0]).toBeGreaterThan(scan.length)
    expect(saved[1]).toBe(saved[0])
    expect(modules).toEqual(['images', 'writer'])
})

test('saves changes when the writer can no longer be loaded', async ({
    page,
}) => {
    const writer = /\/rentnerpdf_viewer_writer-[\w-]+\.wasm$/
    const form = pdfFromObjects([
        '<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R] >> >>',
        '<< /Type /Pages /Count 1 /Kids [3 0 R] >>',
        '<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Resources << >> /Annots [4 0 R] >>',
        '<< /Type /Annot /Subtype /Widget /F 4 /FT /Tx /Rect [20 100 180 130] /T (contact) /TU (Contact) /V (Before) >>',
    ])
    // The field of a form is enough for the module to load, and so is the
    // first comment on a page without one.
    await openSourceFixture(page)
    const [loaded] = await Promise.all([
        page.waitForResponse(writer),
        choose(page, form),
    ])
    await loaded.finished()
    await page.route(writer, (route) => route.abort())
    await page.getByLabel('Contact').fill('After')
    await choose(page, await download(page))
    await expect(page.getByLabel('Contact')).toHaveValue('After')
    await page.unroute(writer)

    await openSourceFixture(page)
    await choose(page, textPdf('Plain'))
    await expect(pageCanvas(page, 1)).toBeInViewport()
    await page.getByRole('region', { name: 'PDF pages' }).press('b')
    await button(page, 'Comments').click()
    const [added] = await Promise.all([
        page.waitForResponse(writer),
        (async () => {
            await button(page, 'Add a comment').click()
            // The layer for the comment lies above the canvas.
            await pageCanvas(page, 1).click({ force: true })
        })(),
    ])
    await added.finished()
    await page.route(writer, (route) => route.abort())
    expect((await download(page)).toString('latin1')).toContain('/Text')
})

/** A PDF with one page of Helvetica text. */
function textPdf(text: string): Buffer {
    return pdfFromObjects([
        '<< /Type /Catalog /Pages 2 0 R >>',
        '<< /Type /Pages /Count 1 /Kids [3 0 R] >>',
        '<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Resources << /Font << /F 5 0 R >> >> /Contents 4 0 R >>',
        stream(`BT /F 18 Tf 40 100 Td (${text}) Tj ET`),
        '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>',
    ])
}

test('opens PDFs and direct layouts where the page may not compile WebAssembly', async ({
    page,
}) => {
    // A policy without 'wasm-unsafe-eval' for the page. The worker script
    // comes with no policy of its own, so the worker may compile. Firefox
    // cannot pass the module it compiled to such a page (#392).
    await page.route(
        ({ pathname }) => pathname === '/viewer.html',
        async (route) => {
            const response = await route.fetch()
            await route.fulfill({
                response,
                headers: {
                    ...response.headers(),
                    'content-security-policy': "script-src 'self'",
                },
            })
        },
    )
    await openSourceFixture(page)
    expect(
        await page.evaluate(() =>
            WebAssembly.compile(
                new Uint8Array([0, 0x61, 0x73, 0x6d, 1, 0, 0, 0]),
            ).then(
                () => 'compiled',
                (error: unknown) => (error as Error).name,
            ),
        ),
    ).toBe('CompileError')
    function text(value: string) {
        return page.locator('[data-text-layer]').getByText(value)
    }
    function openLayout(value: string) {
        return page.evaluate(
            (line) =>
                window.openViewerSource({
                    document: {
                        pages: [{ children: [{ t: 'text', text: line }] }],
                    },
                }),
            value,
        )
    }

    // Each document compiles its engine in a worker of its own.
    await choose(page, textPdf('First PDF'))
    await expect(text('First PDF')).toBeVisible()
    await choose(page, textPdf('Second PDF'))
    await expect(text('Second PDF')).toBeVisible()
    await openLayout('First layout')
    await expect(text('First layout')).toBeVisible()
    await openLayout('Second layout')
    await expect(text('Second layout')).toBeVisible()
    await expect(page.getByTestId('viewer-error')).toBeEmpty()
})

test('opens a relative URL string and then a URL instance', async ({
    page,
}) => {
    await openSourceFixture(page)
    await Promise.all([
        serveInvoice(page, '/viewer-sources/string.pdf', 0),
        serveInvoice(page, '/viewer-sources/url.pdf', 1),
    ])
    await page.evaluate(() =>
        window.openViewerSource('viewer-sources/string.pdf'),
    )
    await expectRevision(page, 0)
    await page.evaluate(() =>
        window.openViewerSource(
            new URL('/viewer-sources/url.pdf', location.href),
        ),
    )
    await expectRevision(page, 1)
})

test('opens a Blob and a PDF selected from the local file input', async ({
    page,
}) => {
    await openSourceFixture(page)
    await openBlob(page, 0)
    await expectRevision(page, 0)
    await page.getByLabel('PDF file').setInputFiles({
        name: 'invoice.pdf',
        mimeType: 'application/pdf',
        buffer: await invoiceBytes(page, 1),
    })
    await expectRevision(page, 1)
})

test('reports HTTP errors and non-PDF responses and recovers with a valid source', async ({
    page,
}) => {
    await openSourceFixture(page)
    await page.route('**/viewer-sources/missing.pdf', (route) =>
        route.fulfill({ status: 404, body: 'Not found' }),
    )
    await page.route('**/viewer-sources/html.pdf', (route) =>
        route.fulfill({ contentType: 'text/html', body: '<p>Not a PDF</p>' }),
    )
    async function expectInvalidDocument() {
        await expect(page.getByRole('alert')).toHaveText(
            'Could not open the PDF.',
        )
        await expect(page.getByTestId('viewer-error')).toHaveText(
            'INVALID_DOCUMENT',
        )
        await expect(pageCanvas(page, 1)).toHaveCount(0)
    }

    await page.evaluate(() =>
        window.openViewerSource('/viewer-sources/missing.pdf'),
    )
    await expectInvalidDocument()
    await openBlob(page, 0)
    await expectRevision(page, 0)

    await page.evaluate(() =>
        window.openViewerSource('/viewer-sources/html.pdf'),
    )
    await expectInvalidDocument()
    await openBlob(page, 1)
    await expectRevision(page, 1)
    await expect(page.getByTestId('viewer-error')).toHaveText('')
})

test('aborts an in-progress URL when the reader switches sources', async ({
    page,
}) => {
    await openSourceFixture(page)
    const slowPath = '/viewer-sources/slow.pdf'
    function matchSlow(request: Request) {
        return new URL(request.url()).pathname === slowPath
    }
    // Keep this request pending until the viewer aborts it.
    await page.route(`**${slowPath}`, () => undefined)
    await serveInvoice(page, '/viewer-sources/replacement.pdf', 1)
    await Promise.all([
        page.waitForRequest(matchSlow),
        page.evaluate((path) => window.openViewerSource(path), slowPath),
    ])
    await expect(page.getByText('Opening PDF…')).toBeVisible()

    await Promise.all([
        page.waitForEvent('requestfailed', { predicate: matchSlow }),
        page.evaluate(() =>
            window.openViewerSource('/viewer-sources/replacement.pdf'),
        ),
        expectRevision(page, 1),
    ])
    await expect(page.getByTestId('viewer-error')).toHaveText('')
})

test('fits a narrow viewport until the reader selects a zoom level', async ({
    page,
}) => {
    await page.setViewportSize({ width: 390, height: 840 })
    await page.goto('/viewer.html')
    await expectRevision(page, 0)
    const pages = page.getByRole('region', { name: 'PDF pages' })
    expect(
        await pages.evaluate((pane) => pane.scrollWidth <= pane.clientWidth),
    ).toBe(true)
    const zoom = page.getByLabel('Zoom level')
    await expect(zoom).not.toHaveText('100%')
    await page.getByRole('button', { name: 'Zoom in' }).click()
    const chosen = await zoom.textContent()
    await page.setViewportSize({ width: 1024, height: 840 })
    await expect(pageCanvas(page, 1)).toBeInViewport()
    await expect(zoom).toHaveText(chosen ?? '')
})

test('navigates, zooms and scrolls a large PDF, replaces it, and recovers from malformed bytes', async ({
    page,
}) => {
    const errors: string[] = []
    page.on('pageerror', (error) => errors.push(error.message))
    await page.goto('/viewer.html?size=large')
    await expectRevision(page, 0)

    const pages = page.getByRole('region', { name: 'PDF pages' })
    const input = page.getByLabel('Page number')
    const next = page.getByRole('button', { name: 'Next page' })
    const previous = page.getByRole('button', { name: 'Previous page' })
    await expect(previous).toBeDisabled()
    await next.click()
    await expect(pageCanvas(page, 2)).toBeInViewport()
    await previous.click()
    await expect(pageCanvas(page, 1)).toBeInViewport()

    async function canvasWidth() {
        return Number(await pageCanvas(page, 1).getAttribute('width'))
    }
    const width = await canvasWidth()
    await page.getByRole('button', { name: 'Zoom in' }).click()
    await expect.poll(canvasWidth).toBeGreaterThan(width)
    await page.getByRole('button', { name: 'Zoom out' }).click()
    await expect.poll(canvasWidth).toBe(width)

    await input.fill('15')
    await input.press('Enter')
    await expect(input).toHaveValue('15')
    await expect(pageCanvas(page, 15)).toBeInViewport()
    const displayedCount = await page.getByText(/^of \d+$/).textContent()
    const pageCount = Number(displayedCount?.slice(3))
    expect(pageCount).toBeGreaterThan(15)
    await pages.evaluate((region) => {
        region.scrollTop = 0
        region.scrollTop = region.scrollHeight
    })
    await expect(pageCanvas(page, pageCount)).toBeInViewport()
    await expect(next).toBeDisabled()

    await page.getByRole('button', { name: 'Single invoice' }).click()
    await expectRevision(page, 1)
    await expect(input).toHaveValue('1')
    await expect(next).toBeDisabled()

    await page.getByRole('button', { name: 'Invalid PDF' }).click()
    await expect(page.getByText('Could not open the PDF.')).toBeVisible()
    await expect(page.getByTestId('viewer-error')).toHaveText(
        'INVALID_DOCUMENT',
    )
    await expect(pageCanvas(page, 1)).toHaveCount(0)

    await page.getByRole('button', { name: 'Single invoice' }).click()
    await expectRevision(page, 3)
    await expect(page.getByTestId('viewer-error')).toHaveText('')
    expect(errors).toEqual([])
})
