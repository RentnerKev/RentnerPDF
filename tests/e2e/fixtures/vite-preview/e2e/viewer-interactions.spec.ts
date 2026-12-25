import { buffer } from 'node:stream/consumers'
import { expect, type Page, test } from '@playwright/test'

const guide = 'https://viewer-links.example/guide'
const remoteFile = 'file:///viewer-links.example/guide'
function pages(page: Page) {
    return page.getByRole('region', { name: 'PDF pages' })
}
function viewer(page: Page) {
    return page.getByRole('region', { name: 'PDF viewer' })
}
function sheet(page: Page, number: number) {
    return pages(page).locator(`[data-page-number="${number}"]`)
}
function canvas(page: Page, number: number) {
    return sheet(page, number).getByRole('img', {
        name: `Page ${number}`,
        exact: true,
    })
}
function text(page: Page, name: string) {
    return page.locator('[data-text-layer]').getByText(name, { exact: true })
}

async function openInteractionFixture(page: Page, mode = 'bytes') {
    await page.goto(`/viewer.html?mode=${mode}&interactions`)
    await expect(canvas(page, 1)).toBeInViewport()
}

async function interactionBytes(page: Page): Promise<Buffer> {
    return Buffer.from(
        await page.evaluate(async () =>
            Array.from(await window.createInteractionBytes()),
        ),
    )
}

declare global {
    interface Window {
        viewerPrintBytes?: Promise<number[]>
    }
}

test('selects text from a painted PDF and copies it with the keyboard', async ({
    page,
}) => {
    await openInteractionFixture(page)
    await text(page, 'CopyToken42').dblclick()
    await expect
        .poll(() => page.evaluate(() => getSelection()?.toString()))
        .toBe('CopyToken42')

    await page.keyboard.press('ControlOrMeta+C')
    await page.evaluate(() => {
        const pasteTarget = document.createElement('textarea')
        pasteTarget.setAttribute('aria-label', 'Paste target')
        document.body.append(pasteTarget)
    })
    const pasteTarget = page.getByRole('textbox', { name: 'Paste target' })
    await pasteTarget.press('ControlOrMeta+V')
    await expect(pasteTarget).toHaveValue('CopyToken42')
})

test('keeps the host form independent from viewer inputs', async ({ page }) => {
    await openInteractionFixture(page)
    await page.evaluate(() => {
        const root = document.getElementById('root')!
        const form = document.createElement('form')
        const field = document.createElement('input')
        field.setAttribute('aria-label', 'Invoice number')
        form.addEventListener('submit', (event) => {
            event.preventDefault()
            form.dataset.submitted = field.value
        })
        root.before(form)
        form.append(field, root)
    })
    await page.getByRole('button', { name: 'Search PDF' }).click()
    const invoice = page.getByLabel('Invoice number')
    await invoice.fill('42')
    await invoice.press('Enter')
    await expect(page.locator('form')).toHaveAttribute('data-submitted', '42')
    expect(
        await viewer(page)
            .locator('input, select')
            .evaluateAll((fields) =>
                fields.every(
                    (field) => (field as HTMLInputElement).form === null,
                ),
            ),
    ).toBe(true)
})

test('ignores Enter while composing a page number or search term', async ({
    page,
}) => {
    await openInteractionFixture(page)
    const composing = { key: 'Enter', isComposing: true }
    const number = page.getByLabel('Page number')
    await number.fill('999')
    await number.dispatchEvent('keydown', composing)
    await expect(number).toHaveValue('999')
    await number.press('Escape')
    await page.getByRole('button', { name: 'Search PDF' }).click()
    const find = page.getByRole('searchbox', { name: 'Find in document' })
    await find.fill('spotted koala')
    const status = page.getByRole('search').getByRole('status')
    await expect(status).toHaveText('1 of 3')
    await find.dispatchEvent('keydown', composing)
    await expect(status).toHaveText('1 of 3')
    await find.press('Enter')
    await expect(status).toHaveText('2 of 3')
})

for (const mode of ['bytes', 'document']) {
    test(`finds and highlights matches across pages in the ${mode} viewer`, async ({
        page,
    }) => {
        await openInteractionFixture(page, mode)
        const pane = pages(page)
        await pane.press('ControlOrMeta+F')
        const find = page.getByRole('searchbox', { name: 'Find in document' })
        await expect(find).toBeFocused()
        await find.fill('spotted koala')
        await expect(page.getByText('1 of 3', { exact: true })).toBeVisible()
        await expect(
            sheet(page, 1).locator('mark[data-current="true"]'),
        ).toBeInViewport()

        await page.getByRole('button', { name: 'Next match' }).click()
        await expect(page.getByText('2 of 3', { exact: true })).toBeVisible()
        await expect(
            sheet(page, 2).locator('mark[data-current="true"]'),
        ).toBeInViewport()
        await pane.press('F3')
        await expect(page.getByText('3 of 3', { exact: true })).toBeVisible()
        await expect(
            sheet(page, 3).locator('mark[data-current="true"]'),
        ).toBeInViewport()

        await page.getByRole('button', { name: 'Previous match' }).click()
        await expect(
            sheet(page, 2).locator('mark[data-current="true"]'),
        ).toBeInViewport()
        await find.fill('no matching text')
        await expect(
            page.getByText('No matches', { exact: true }),
        ).toBeVisible()
        await expect(pane.locator('mark')).toHaveCount(0)
        await pane.press('Escape')
        await expect(find).toHaveCount(0)
    })

    test(`opens safe links in the ${mode} viewer`, async ({ page }) => {
        await page.context().route(guide, (route) =>
            route.fulfill({
                contentType: 'text/html',
                body: 'Viewer guide',
            }),
        )
        await openInteractionFixture(page, mode)
        const external = pages(page).locator(`a[href="${guide}"]`)
        const [popup] = await Promise.all([
            page.waitForEvent('popup'),
            external.click(),
        ])
        await expect(popup.locator('body')).toHaveText('Viewer guide')
        expect(await popup.evaluate(() => window.opener)).toBeNull()
        await popup.close()

        await pages(page)
            .getByRole('link', { name: 'Go to page 2' })
            .press('Enter')
        await expect(page.getByLabel('Page number')).toHaveValue('2')
        await expect(canvas(page, 2)).toBeInViewport()
    })
}

test('does not expose a file URI action from supplied PDF bytes', async ({
    page,
}) => {
    await page.goto('/viewer.html?mode=sources')
    await expect(page.getByLabel('PDF file')).toBeVisible()
    const pdf = await interactionBytes(page)
    const offset = pdf.indexOf(guide)
    expect(offset).toBeGreaterThan(-1)
    // Keep xref offsets intact while changing the generated action's scheme.
    expect(remoteFile.length).toBe(guide.length)
    pdf.write(remoteFile, offset, 'ascii')
    await page.getByLabel('PDF file').setInputFiles({
        name: 'unsafe-uri.pdf',
        mimeType: 'application/pdf',
        buffer: pdf,
    })
    await expect(text(page, 'External guide')).toBeVisible()
    await expect(
        pages(page).getByRole('link', { name: 'Go to page 2' }),
    ).toBeVisible()
    await expect(pages(page).locator(`a[href="${remoteFile}"]`)).toHaveCount(0)
    await expect(pages(page).getByRole('link')).toHaveCount(1)
})

test('downloads and prints the original PDF bytes', async ({ page }) => {
    await page.addInitScript(() => {
        const prototype = HTMLIFrameElement.prototype
        const property = Object.getOwnPropertyDescriptor(
            prototype,
            'contentWindow',
        )
        const original = property?.get
        if (original === undefined)
            throw new Error('Missing iframe window getter')
        Object.defineProperty(prototype, 'contentWindow', {
            ...property,
            get(this: HTMLIFrameElement) {
                if (!this.src.startsWith('blob:')) return original.call(this)
                const url = this.src
                return {
                    focus: () => undefined,
                    print: () => {
                        window.viewerPrintBytes = fetch(url)
                            .then((response) => response.arrayBuffer())
                            .then((bytes) => Array.from(new Uint8Array(bytes)))
                    },
                }
            },
        })
    })
    await page.goto('/viewer.html?mode=sources&fileName=original.pdf')
    await expect(page.getByLabel('PDF file')).toBeVisible()
    const original = await interactionBytes(page)
    await page.evaluate(
        (bytes) => window.openViewerSource(new Uint8Array(bytes)),
        [...original],
    )
    await expect(canvas(page, 1)).toBeInViewport()

    const [download] = await Promise.all([
        page.waitForEvent('download'),
        page.getByRole('button', { name: 'Download PDF' }).click(),
    ])
    expect(download.suggestedFilename()).toBe('original.pdf')
    expect(await buffer(await download.createReadStream())).toEqual(original)

    await page.getByRole('button', { name: 'Print PDF' }).click()
    await page.waitForFunction(() => window.viewerPrintBytes !== undefined)
    const printed = await page.evaluate(() => window.viewerPrintBytes)
    expect(Buffer.from(printed ?? [])).toEqual(original)
})

test('rotates a painted page, switches fullscreen, and navigates with the keyboard', async ({
    page,
}) => {
    await openInteractionFixture(page)
    const pane = pages(page)
    const number = page.getByLabel('Page number')
    await pane.press('End')
    await expect(number).toHaveValue('3')
    await pane.press('PageUp')
    await expect(number).toHaveValue('2')
    await expect(canvas(page, 2)).toBeInViewport()

    function aspectRatio() {
        return canvas(page, 2).evaluate((element) => {
            const { width, height } = element.getBoundingClientRect()
            return width / height
        })
    }
    expect(await aspectRatio()).toBeLessThan(1)
    await page.getByRole('button', { name: 'Rotate clockwise' }).click()
    await expect.poll(aspectRatio).toBeGreaterThan(1)
    await expect(number).toHaveValue('2')
    await expect(text(page, 'Details page')).toBeInViewport()
    await pane.press('R')
    await expect.poll(aspectRatio).toBeLessThan(1)

    await page.getByRole('button', { name: 'Enter fullscreen' }).click()
    function fullscreen() {
        return viewer(page).evaluate(
            (element) => document.fullscreenElement === element,
        )
    }
    await expect.poll(fullscreen).toBe(true)
    await page.getByRole('button', { name: 'Exit fullscreen' }).click()
    await expect.poll(fullscreen).toBe(false)
})

test('keeps enabled toolbar controls and hides explicitly disabled ones', async ({
    page,
}) => {
    await page.goto('/viewer.html?interactions&toolbar=limited')
    await expect(canvas(page, 1)).toBeInViewport()
    await expect(page.getByRole('button', { name: 'Next page' })).toBeEnabled()
    await expect(
        page.getByRole('button', { name: 'Rotate clockwise' }),
    ).toBeEnabled()
    await expect(page.getByRole('button', { name: 'Search PDF' })).toHaveCount(
        0,
    )
    await expect(
        page.getByRole('button', { name: 'Download PDF' }),
    ).toHaveCount(0)
    await expect(page.getByRole('button', { name: 'Print PDF' })).toHaveCount(0)
    await pages(page).press('ControlOrMeta+F')
    await expect(
        page.getByRole('searchbox', { name: 'Find in document' }),
    ).toHaveCount(0)

    await page.goto('/viewer.html?interactions&toolbar=none')
    await expect(canvas(page, 1)).toBeInViewport()
    await expect(viewer(page).getByRole('button')).toHaveCount(0)
})
