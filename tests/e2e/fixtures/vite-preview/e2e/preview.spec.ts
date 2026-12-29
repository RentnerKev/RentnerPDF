import { expect, type Page, test } from '@playwright/test'
import type { RendererLog } from '../src/preview/renderer-log.ts'
import { builtInPdfViewer } from './built-in-pdf-viewer.ts'

// `<PdfPreview>` and `usePdf()` from `@rentnerkev/pdf/react` in a React app
// built for production: rendering, debouncing, cancellation by a newer
// draft, failures, a hidden and revealed Activity, and unmounting.

test.use(builtInPdfViewer)

function preview(page: Page) {
    return page.locator('iframe[title="Invoice preview"]')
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

async function previewUrl(page: Page): Promise<string> {
    const url = await preview(page).getAttribute('src')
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

test('shows the PDF in an iframe and the state of usePdf', async ({ page }) => {
    await expect(page.getByTestId('pages')).toHaveText('2')
    await expect(page.getByTestId('error')).toHaveText('')
    expect(await served(page, await previewUrl(page))).toBe('pdf')
    const download = await page.getByTestId('download').getAttribute('href')
    expect(await served(page, download ?? '')).toBe('pdf')
})

test('typing renders once after the debounce delay and revokes the old PDF', async ({
    page,
}) => {
    const before = await log(page, 'status')
    const oldUrl = await previewUrl(page)
    // Five changes within the 200 ms debounce delay.
    await page.getByLabel('Customer').pressSequentially(' AG', { delay: 30 })
    await expect(status(page)).toHaveText('rendering')
    await expect(status(page)).toHaveText('done')
    const after = await log(page, 'status')
    expect(after.started - before.started).toBe(1)
    await expect(preview(page)).not.toHaveAttribute('src', oldUrl)
    expect(await served(page, oldUrl)).toBe('revoked')
    expect(await served(page, await previewUrl(page))).toBe('pdf')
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

test('a failing document keeps the previous PDF', async ({ page }) => {
    const url = await previewUrl(page)
    await page.getByLabel('Broken document').check()
    await expect(status(page)).toHaveText('failed')
    await expect(page.getByTestId('error')).toHaveText('UNSUPPORTED_IMAGE')
    await expect(preview(page)).toHaveAttribute('src', url)
    expect(await served(page, url)).toBe('pdf')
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
    await previewUrl(page)
    await expect(page.getByRole('alert')).toHaveCount(0)
    await expect(page.getByTestId('reported')).toHaveText('UNSUPPORTED_IMAGE')
})

test('a hidden Activity keeps its PDF; revealing it renders nothing again', async ({
    page,
}) => {
    const before = await log(page, 'status')
    const hiddenUrl = await previewUrl(page)
    await page.getByLabel('Show preview').uncheck()
    await expect(preview(page)).toBeHidden()
    // Hidden Activities disconnect their effects, which revoke the URL.
    await expect
        .poll(() => served(page, hiddenUrl), { timeout: 10_000 })
        .toBe('revoked')
    await page.getByLabel('Show preview').check()
    await expect(preview(page)).toBeVisible()
    await expect(status(page)).toHaveText('done')
    const revealedUrl = await previewUrl(page)
    expect(revealedUrl).not.toBe(hiddenUrl)
    expect(await served(page, revealedUrl)).toBe('pdf')
    expect(await log(page, 'status')).toEqual(before)
})

test('unmounting revokes the object URLs', async ({ page }) => {
    const url = await previewUrl(page)
    const download = await page.getByTestId('download').getAttribute('href')
    await page.getByLabel('Mount preview').uncheck()
    await expect(preview(page)).toHaveCount(0)
    expect(await served(page, url)).toBe('revoked')
    expect(await served(page, download ?? '')).toBe('revoked')
})
