import { expect, type Page, test } from '@playwright/test'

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

test('opens direct layout with a loading state then displays the first page', async ({
    page,
}) => {
    let releaseAsset: (() => void) | undefined
    const asset = new Promise<void>((resolve) => {
        releaseAsset = resolve
    })
    await page.route('**/rentnerpdf_viewer.wasm', async (route) => {
        await asset
        await route.continue()
    })
    try {
        await page.goto('/viewer.html?mode=document', {
            waitUntil: 'domcontentloaded',
        })
        await expect(page.getByText('Opening PDF…')).toBeVisible()
    } finally {
        releaseAsset?.()
    }
    await expectRevision(page, 0)
    await expect(page.getByRole('button', { name: 'Next page' })).toBeDisabled()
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
