import { expect, type Page, test } from '@playwright/test'
import type { RendererLog } from '../src/preview/renderer-log.ts'

// `<PdfPreview>` and `usePdf()` from `@rentnerkev/pdf/react` in a React app
// built for production: rendering, debouncing, cancellation by a newer
// draft, failures, a hidden and revealed Activity, and unmounting.

/** The pages of the live preview. */
function preview(page: Page) {
    return page.getByRole('region', { name: 'Invoice preview' })
}

function status(page: Page) {
    return page.getByTestId('status')
}

function log(page: Page, name: 'preview' | 'status'): Promise<RendererLog> {
    return page.evaluate(
        (key) => ({ ...window.previewLog[key] }) as RendererLog,
        name,
    )
}

/** What an object URL serves now: a PDF, or nothing after its revocation. */
function served(page: Page, url: string): Promise<'pdf' | 'revoked'> {
    return page.evaluate(async (target) => {
        try {
            const response = await fetch(target)
            const bytes = new Uint8Array(await response.arrayBuffer())
            return new TextDecoder().decode(bytes.subarray(0, 5)) === '%PDF-'
                ? 'pdf'
                : 'revoked'
        } catch {
            return 'revoked'
        }
    }, url)
}

/** The object URL of `usePdf`, which the download link has. */
async function pdfUrl(page: Page): Promise<string> {
    const url = await page.getByTestId('download').getAttribute('href')
    expect(url).toMatch(/^blob:/)
    return url ?? ''
}

const pageErrors = new WeakMap<Page, string[]>()

test.beforeEach(async ({ page }) => {
    const errors: string[] = []
    pageErrors.set(page, errors)
    page.on('pageerror', (error) => errors.push(error.message))
    await page.goto('/')
    await expect(status(page)).toHaveText('done')
})

test.afterEach(({ page }) => {
    expect(pageErrors.get(page)).toEqual([])
})

test('shows the pages and the state of usePdf', async ({ page }) => {
    await expect(page.getByTestId('pages')).toHaveText('2')
    await expect(page.getByTestId('error')).toHaveText('')
    await expect(preview(page)).toContainText('Example Ltd')
    expect(await served(page, await pdfUrl(page))).toBe('pdf')
})

test('the preview follows the typing', async ({ page }) => {
    await expect(preview(page)).toContainText('Example Ltd')
    const customer = page.getByLabel('Customer')
    await customer.press('End')
    await customer.pressSequentially(' AG', { delay: 30 })
    await expect(preview(page)).toContainText('Example Ltd AG')
})

test('typing renders once after the debounce delay and revokes the old PDF', async ({
    page,
}) => {
    const before = await log(page, 'status')
    const oldUrl = await pdfUrl(page)
    // Five changes within the 200 ms debounce delay.
    await page.getByLabel('Customer').pressSequentially(' AG', { delay: 30 })
    await expect(status(page)).toHaveText('rendering')
    await expect(status(page)).toHaveText('done')
    const after = await log(page, 'status')
    expect(after.started - before.started).toBe(1)
    const newUrl = await pdfUrl(page)
    expect(newUrl).not.toBe(oldUrl)
    expect(await served(page, oldUrl)).toBe('revoked')
    expect(await served(page, newUrl)).toBe('pdf')
})

test('a newer draft cancels the render in progress', async ({ page }) => {
    const before = await log(page, 'status')
    const items = page.getByLabel('Items')
    await items.fill('400')
    // The render has started: its component waits for its data now.
    await page.waitForFunction(
        (started) => window.previewLog.status.started > started,
        before.started,
    )
    await items.fill('3')
    await expect(status(page)).toHaveText('done')
    await expect(page.getByTestId('pages')).toHaveText('1')
    const after = await log(page, 'status')
    expect(after.aborted - before.aborted).toBe(1)
    expect(after.completed - before.completed).toBe(1)
})

test('a failing document keeps the previous PDF and its pages', async ({
    page,
}) => {
    await expect(preview(page)).toContainText('Example Ltd')
    const url = await pdfUrl(page)
    await page.getByLabel('Broken document').check()
    await expect(status(page)).toHaveText('failed')
    await expect(page.getByTestId('error')).toHaveText('UNSUPPORTED_IMAGE')
    expect(await pdfUrl(page)).toBe(url)
    expect(await served(page, url)).toBe('pdf')
    await expect(preview(page)).toContainText('Example Ltd')
    await expect(page.getByTestId('reported')).toHaveText('UNSUPPORTED_IMAGE')
    await expect(page.getByRole('alert')).toHaveCount(0)
    await page.getByLabel('Broken document').uncheck()
    await expect(status(page)).toHaveText('done')
    await expect(page.getByTestId('error')).toHaveText('')
})

test('a document that fails at first shows its error until it is right', async ({
    page,
}) => {
    await page.goto('/?broken')
    await expect(page.getByRole('alert')).toHaveText('UNSUPPORTED_IMAGE')
    await expect(page.getByTestId('fallback')).toHaveCount(0)
    await expect(preview(page)).toHaveCount(0)
    await page.getByLabel('Broken document').uncheck()
    await expect(preview(page)).toContainText('Example Ltd')
    await expect(page.getByRole('alert')).toHaveCount(0)
    await expect(page.getByTestId('reported')).toHaveText('UNSUPPORTED_IMAGE')
})

test('a hidden Activity keeps its PDF; revealing it renders nothing again', async ({
    page,
}) => {
    const before = await log(page, 'status')
    await expect(preview(page)).toContainText('Example Ltd')
    const hiddenUrl = await pdfUrl(page)
    await page.getByLabel('Show preview').uncheck()
    await expect(preview(page)).toBeHidden()
    // Hidden Activities disconnect their effects, which revoke the URL.
    await expect
        .poll(() => served(page, hiddenUrl), { timeout: 10_000 })
        .toBe('revoked')
    await page.getByLabel('Show preview').check()
    await expect(preview(page)).toBeVisible()
    await expect(preview(page)).toContainText('Example Ltd')
    await expect(status(page)).toHaveText('done')
    const revealedUrl = await pdfUrl(page)
    expect(revealedUrl).not.toBe(hiddenUrl)
    expect(await served(page, revealedUrl)).toBe('pdf')
    expect(await log(page, 'status')).toEqual(before)
})

test('unmounting revokes the object URL', async ({ page }) => {
    await expect(preview(page)).toBeVisible()
    const url = await pdfUrl(page)
    await page.getByLabel('Mount preview').uncheck()
    await expect(preview(page)).toHaveCount(0)
    expect(await served(page, url)).toBe('revoked')
})
