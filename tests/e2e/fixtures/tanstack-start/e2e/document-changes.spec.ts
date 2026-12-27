import { readFile, writeFile } from 'node:fs/promises'
import { setTimeout as wait } from 'node:timers/promises'
import { expect, type Locator, type Page, test } from '@playwright/test'

// Modules of this app change in `vite dev` while its page /documents is open.
// The consumer check runs these tests in the directory of the app, one after
// the other.

let errors: string[] = []
/** The PDFs and previews that the page asked for. */
let renders: string[] = []

test.beforeEach(async ({ page }) => {
    errors = []
    renders = []
    page.on('pageerror', (error) => errors.push(String(error)))
    page.on('console', (message) => {
        if (message.type() === 'error') errors.push(message.text())
    })
    await page.goto('/documents')
    await expectBoth(page, 'Musterkunde AG')
    // It is gone after a reload of the page.
    await page.getByLabel('Notiz').fill('Rückfrage zur Rechnung')
    page.on('request', (request) => {
        const { pathname } = new URL(request.url())
        if (/^\/api\/(?:invoices|preview)/.test(pathname))
            renders.push(pathname)
    })
})

test.afterEach(async ({ page }) => {
    await expect(page.getByLabel('Notiz')).toHaveValue('Rückfrage zur Rechnung')
    expect(errors).toEqual([])
})

/** The text of the pages in the viewer. */
function viewer(page: Page): Locator {
    return page.getByRole('region', { name: 'PDF viewer', exact: true })
}

/** The text of the pages in the live preview. */
function preview(page: Page): Locator {
    return page.getByRole('region', { name: 'PDF preview', exact: true })
}

/** Waits until the viewer and the live preview show a text. */
async function expectBoth(page: Page, text: string): Promise<void> {
    await Promise.all(
        [viewer(page), preview(page)].map((pages) =>
            expect(pages).toContainText(text),
        ),
    )
}

/** Whether the first page on the screen has pixels of a color. */
function hasColor(pages: Locator, color: readonly number[]): Promise<boolean> {
    return pages
        .locator('[data-page-number="1"] canvas')
        .first()
        .evaluate((element, [red = 0, green = 0, blue = 0]) => {
            const { width, height } = element as HTMLCanvasElement
            if (width === 0 || height === 0) return false
            const context = new OffscreenCanvas(width, height).getContext('2d')
            if (!context) throw new Error('No 2D canvas')
            context.drawImage(element as HTMLCanvasElement, 0, 0)
            const { data } = context.getImageData(0, 0, width, height)
            for (let index = 0; index < data.length; index += 4)
                if (
                    data[index] === red &&
                    data[index + 1] === green &&
                    data[index + 2] === blue
                )
                    return true
            return false
        }, color)
}

/** Waits until the viewer and the live preview have a color, or lose it. */
async function expectColor(
    page: Page,
    color: readonly number[],
    shown: boolean,
): Promise<void> {
    await expect
        .poll(() =>
            Promise.all(
                [viewer(page), preview(page)].map((pages) =>
                    hasColor(pages, color),
                ),
            ),
        )
        .toEqual([shown, shown])
}

/** Replaces `from` in a file of the app while `check` runs. */
async function withChange(
    file: string,
    [from, to]: readonly [string, string],
    check: () => Promise<void>,
): Promise<void> {
    const source = await readFile(file, 'utf8')
    expect(source).toContain(from)
    await writeFile(file, source.replace(from, to))
    try {
        await check()
    } finally {
        // Vite's file watcher drops a second change of a file within 50 ms.
        await wait(200)
        await writeFile(file, source)
    }
}

for (const { name, file, from, to } of [
    {
        name: 'component',
        file: 'src/pdf/invoice.tsx',
        from: 'Seite <PageNumber',
        to: 'Blatt <PageNumber',
    },
    {
        name: 'text that only the server has',
        file: 'src/pdf/invoice-data.ts',
        from: 'Musterkunde AG',
        to: 'Probekunde AG',
    },
])
    test(`a changed ${name} reaches the open page`, async ({ page }) => {
        const [before = ''] = from.split(' ')
        const [after = ''] = to.split(' ')
        await expectBoth(page, before)
        await withChange(file, [from, to], () => expectBoth(page, after))
        await expectBoth(page, before)
    })

test('changed tokens reach the open page', async ({ page }) => {
    const teal = [0x0f, 0x76, 0x6e]
    const red = [0xb9, 0x1c, 0x1c]
    await expectColor(page, teal, true)
    await expectColor(page, red, false)
    await withChange(
        'src/styles.css',
        ['--color-brand: #0f766e', '--color-brand: #b91c1c'],
        () => expectColor(page, red, true),
    )
    await expectColor(page, red, false)
})

test('the viewer stays at its page', async ({ page }) => {
    const pages = viewer(page)
    await pages.getByRole('button', { name: 'Next page' }).click()
    const current = pages.getByRole('textbox', {
        name: 'Page number',
        exact: true,
    })
    await expect(current).toHaveValue('2')
    await withChange(
        'src/pdf/invoice.tsx',
        ['Seite <PageNumber', 'Blatt <PageNumber'],
        async () => {
            await expect(pages).toContainText('Blatt 2')
            await expect(current).toHaveValue('2')
        },
    )
    await expect(pages).toContainText('Seite 2')
    await expect(current).toHaveValue('2')
})

test('other modules leave the PDFs alone', async ({ page, request }) => {
    async function status() {
        return (await request.get('/api/status')).text()
    }
    expect(await status()).toContain('bereit')
    await withChange(
        'src/server/service-status.ts',
        ['bereit', 'gewartet'],
        () => expect.poll(status).toContain('gewartet'),
    )
    await expect.poll(status).toContain('bereit')
    // Fast Refresh handles the components of the page.
    await withChange(
        'src/components/hint.tsx',
        ['bleibt beim Bearbeiten', 'steht nach dem Bearbeiten'],
        () => expect(page.getByText('steht nach dem Bearbeiten')).toBeVisible(),
    )
    await expect(page.getByText('bleibt beim Bearbeiten')).toBeVisible()
    // The page would hear of a change of a document a moment later.
    await page.waitForTimeout(1_000)
    expect(renders).toEqual([])
})
