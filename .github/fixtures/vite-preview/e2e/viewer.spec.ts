import { expect, type Page, type Request, test } from '@playwright/test'

const pageCanvas = (page: Page, number: number) =>
    page.getByRole('img', { name: `Page ${number}`, exact: true })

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

test('starts the PDF engine once a URL shows a PDF and reuses each viewer module', async ({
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
        // The response may be invoice XML, which needs no PDF engine.
        await page.waitForTimeout(500)
        expect(assets).toEqual([])
    } finally {
        release?.()
    }
    await expect.poll(() => assets).toEqual(['pdf'])
    await expectRevision(page, 0)
    expect(assets).toEqual(['pdf'])

    const openLayout = () =>
        page.evaluate(() =>
            window.openViewerSource({
                document: {
                    pages: [
                        { children: [{ t: 'text', text: 'Direct layout' }] },
                    ],
                },
            }),
        )
    const text = page.locator('[data-text-layer]').getByText('Direct layout')
    await openLayout()
    await expect(text).toBeVisible()
    await openBlob(page, 1)
    await expectRevision(page, 1)
    await openLayout()
    await expect(text).toBeVisible()
    expect(assets).toEqual(['pdf', 'layout'])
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
    const expectInvalidDocument = async () => {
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
    const matchSlow = (request: Request) =>
        new URL(request.url()).pathname === slowPath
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

    const canvasWidth = async () =>
        Number(await pageCanvas(page, 1).getAttribute('width'))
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
