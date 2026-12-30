import { readFile } from 'node:fs/promises'
import { expect, type Page, test } from '@playwright/test'

// `<PdfDownload>` without a worker file or an engine: the first click loads
// the engine of the package, which later clicks use again.

const engineFile = /rentnerpdf_(?:worker|wasm)|NotoSans/

function button(page: Page) {
    return page.getByRole('button', { name: /Download|Rendering/ })
}

/** Clicks the button and returns the file that the browser saves. */
async function download(page: Page) {
    const started = page.waitForEvent('download')
    await button(page).click()
    const file = await started
    const bytes = await readFile(await file.path())
    return { name: file.suggestedFilename(), bytes }
}

test('a click renders the document and saves the PDF', async ({ page }) => {
    const requests: string[] = []
    page.context().on('request', (request) => {
        if (engineFile.test(request.url())) requests.push(request.url())
    })
    const workers: string[] = []
    page.on('worker', (worker) => workers.push(worker.url()))
    // Holds the engine back until the test has seen the busy button.
    let release!: () => void
    const seen = new Promise<void>((resolve) => {
        release = resolve
    })
    await page.route(/rentnerpdf_worker/, async (route) => {
        await seen
        await route.continue()
    })
    await page.goto('/built-in.html')
    await expect(button(page)).toHaveText('Download')
    expect(requests).toEqual([])

    const first = download(page)
    await expect(button(page)).toHaveText('Rendering …')
    await expect(button(page)).toHaveAttribute('aria-busy', 'true')
    release()
    const { name, bytes } = await first
    expect(name).toBe('invoice.pdf')
    expect(bytes.subarray(0, 5).toString()).toBe('%PDF-')
    await expect(button(page)).toHaveText('Download')
    await expect(button(page)).not.toHaveAttribute('aria-busy')
    await expect(button(page)).toBeFocused()

    await page.getByLabel('Customer').fill('Another Ltd')
    const second = await download(page)
    expect(second.bytes.equals(bytes)).toBe(false)
    expect(workers).toHaveLength(1)
})

test('downloads a document of React components', async ({ page }) => {
    await page.goto('/built-in.html?react')
    const { bytes } = await download(page)
    expect(bytes.subarray(0, 5).toString()).toBe('%PDF-')
    await expect(page.getByTestId('currency')).toHaveText('Example Ltd: none')
})

test('shows a failed render, and another click tries again', async ({
    page,
}) => {
    await page.route(/rentnerpdf_worker/, (route) =>
        route.fulfill({ status: 404, body: 'Not found' }),
    )
    await page.goto('/built-in.html')
    await button(page).click()
    await expect(page.getByRole('alert')).toContainText(
        "add rentnerPdf() from '@rentnerkev/pdf/vite' to the plugins",
    )
    await expect(button(page)).toHaveText('Download')

    await page.unroute(/rentnerpdf_worker/)
    const { bytes } = await download(page)
    expect(bytes.subarray(0, 5).toString()).toBe('%PDF-')
    await expect(page.getByRole('alert')).toHaveCount(0)
})
