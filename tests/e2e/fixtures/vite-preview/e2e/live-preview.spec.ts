import { expect, type Locator, type Page, test } from '@playwright/test'
import { createEngine, type Engine } from '@rentnerkev/pdf'
import { liveInvoice, type LiveDraft } from '../src/live/documents.ts'
import { canvasOnScreen, pixelForPixel } from './viewer-helpers.ts'

// The live preview (#315) in a browser: the pages on the canvas against the
// exported PDF, updates while typing, clicks, keys and the reader's place.

interface PreviewBody {
    readonly draft: LiveDraft
    readonly request: string
}

function preview(page: Page): Locator {
    return page.getByRole('region', { name: 'PDF preview' })
}

function firstCanvas(page: Page): Locator {
    return preview(page).locator('canvas').first()
}

/** The text layer of a page. */
function pageText(page: Page, index = 0): Locator {
    return preview(page).locator(
        `[data-page-number="${index + 1}"] [data-text-layer]`,
    )
}

function pixels(canvas: Locator): Promise<string> {
    return canvas.evaluate((element) =>
        (element as HTMLCanvasElement).toDataURL(),
    )
}

async function open(page: Page, query = ''): Promise<void> {
    await page.goto(`/live.html?${query}`)
    await expect(pageText(page)).toContainText('Example Ltd')
}

async function chosen(page: Page): Promise<Record<string, unknown>> {
    return JSON.parse(
        (await page.getByTestId('element').textContent()) || '{}',
    ) as Record<string, unknown>
}

test.describe('the pages of the exported PDF', () => {
    for (const name of [
        'shapes',
        'images',
        'opacity',
        'gradients',
        'transforms',
        'shadows',
        'columns',
        'spaced',
        'aligned',
        'emoji',
        'letterhead',
        'fields',
    ])
        test(`${name} look the same`, async ({ page }) => {
            await page.goto(`/live.html?compare=${name}`)
            const canvases = ['Preview', 'PDF'].map((title) =>
                page
                    .getByRole('region', { name: title, exact: true })
                    .locator('canvas')
                    .first(),
            )
            await Promise.all(
                canvases.map((canvas) =>
                    expect
                        .poll(() =>
                            canvas.evaluate(
                                (element) =>
                                    (element as HTMLCanvasElement).width,
                            ),
                        )
                        .toBeGreaterThan(0),
                ),
            )
            const result = await canvases[0]!.evaluate(
                (actual, expected) =>
                    window.comparePixels(
                        actual as HTMLCanvasElement,
                        expected as HTMLCanvasElement,
                    ),
                await canvases[1]!.elementHandle(),
            )
            expect(result.inked).toBeGreaterThan(200)
            expect(result.wrong, JSON.stringify(result)).toBe(0)
        })
})

test.describe('with the engine on a server', () => {
    let engine: Engine
    test.beforeAll(async () => {
        engine = await createEngine()
    })
    test.afterAll(() => engine.close())

    test('follows the input without WebAssembly in the browser', async ({
        page,
    }) => {
        const binaries: string[] = []
        page.on('request', (request) => {
            if (request.url().endsWith('.wasm')) binaries.push(request.url())
        })
        let running = 0
        let overlapping = 0
        await page.route('**/live-preview', async (route) => {
            overlapping = Math.max(overlapping, ++running)
            const { draft, request } = route
                .request()
                .postDataJSON() as PreviewBody
            const bytes = await engine.renderPreview(liveInvoice(draft), {
                request,
            })
            await new Promise((resolve) => setTimeout(resolve, 50))
            running--
            // An aborted request has no page to answer anymore.
            await route.fulfill({ body: Buffer.from(bytes) }).catch(() => {})
        })
        await open(page, 'route=server')
        const before = await pixels(firstCanvas(page))
        const field = page.getByLabel('Customer')
        await field.fill('')
        await field.pressSequentially('Sample Company', { delay: 30 })
        await expect(pageText(page)).toContainText('Sample Company')
        await expect.poll(() => pixels(firstCanvas(page))).not.toBe(before)
        expect(overlapping).toBeLessThanOrEqual(3)
        expect(binaries).toEqual([])
        await expect(page.getByTestId('error')).toBeEmpty()
    })

    test('elements stay clickable when the reader scrolls during an edit', async ({
        page,
    }) => {
        let release: (() => void) | undefined
        let isHeld = false
        await page.route('**/live-preview', async (route) => {
            const { draft, request } = route
                .request()
                .postDataJSON() as PreviewBody
            const bytes = await engine.renderPreview(liveInvoice(draft), {
                request,
            })
            if (isHeld) {
                isHeld = false
                await new Promise<void>((resolve) => {
                    release = resolve
                })
            }
            await route.fulfill({ body: Buffer.from(bytes) }).catch(() => {})
        })
        await open(page, 'route=server&items=150')
        const viewport = page.getByRole('region', { name: 'PDF pages' })
        function scrollTo(top: number) {
            return viewport.evaluate((element, y) => {
                element.scrollTop = y
            }, top)
        }
        const elements = page
            .getByRole('group', { name: 'Elements on page 4' })
            .getByRole('button')
        // Page 4 is known already when the reader comes back to it.
        await scrollTo(1e6)
        await expect(elements.first()).toBeAttached()
        const count = await elements.count()
        await scrollTo(0)
        await expect(elements).toHaveCount(0)
        isHeld = true
        await page.getByLabel('Customer').fill('Edited')
        await expect.poll(() => release !== undefined).toBe(true)
        await scrollTo(1e6)
        await expect(elements).toHaveCount(count)
        // The held answer brings the first pages, the next one page 4.
        const answers = [0, 1].map((index) =>
            page.waitForResponse(
                (response) =>
                    response.url().endsWith('/live-preview') && index-- === 0,
            ),
        )
        release!()
        await Promise.all(answers)
        await page.waitForTimeout(200)
        await expect(elements).toHaveCount(count)
        await elements.first().press('Enter')
        await expect(page.getByTestId('element')).toContainText('"page":3')
    })

    test('shows an error, and keeps the last pages once there are some', async ({
        page,
    }) => {
        let brokenStatus: number | undefined = 500
        await page.route('**/live-preview', async (route) => {
            if (brokenStatus !== undefined)
                return route.fulfill({ status: brokenStatus })
            const { draft, request } = route
                .request()
                .postDataJSON() as PreviewBody
            const bytes = await engine.renderPreview(liveInvoice(draft), {
                request,
            })
            return route.fulfill({ body: Buffer.from(bytes) })
        })
        const alert = page.getByRole('alert')
        await page.goto('/live.html?route=server')
        await expect(alert).toContainText('500')
        await expect(page.getByText('Rendering…')).toHaveCount(0)
        brokenStatus = undefined
        await page.getByLabel('Customer').fill('Right')
        await expect(pageText(page)).toContainText('Right')
        await expect(alert).toHaveCount(0)

        const before = await pixels(firstCanvas(page))
        brokenStatus = 503
        await page.getByLabel('Customer').fill('Lost')
        await expect(page.getByTestId('error')).toContainText('503')
        await expect(alert).toHaveCount(0)
        expect(await pixels(firstCanvas(page))).toBe(before)
        brokenStatus = undefined
        await page.getByLabel('Customer').fill('Found again')
        await expect(pageText(page)).toContainText('Found again')
    })
})

test('a page never disappears while someone types', async ({ page }) => {
    await open(page)
    await page.evaluate(() => {
        const canvas = document.querySelector('section canvas')
        const state = { blank: 0, frames: 0 }
        Object.assign(window, { typing: state })
        function check(): void {
            const now = document.querySelector('section canvas')
            state.frames++
            if (now !== canvas || (now as HTMLCanvasElement).width === 0)
                state.blank++
            requestAnimationFrame(check)
        }
        requestAnimationFrame(check)
    })
    await page
        .getByLabel('Note')
        .pressSequentially(' for your order of last week', { delay: 20 })
    await expect(pageText(page)).toContainText('for your order of last week')
    const typing = await page.evaluate(
        () =>
            (window as unknown as { typing: { blank: number; frames: number } })
                .typing,
    )
    expect(typing.frames).toBeGreaterThan(10)
    expect(typing.blank).toBe(0)
})

// A4 is 595.28 points wide: a canvas squeezed into that width blurs the text.
for (const deviceScaleFactor of [1, 1.5])
    test.describe(`at ${deviceScaleFactor} device pixels per CSS pixel`, () => {
        test.use({ deviceScaleFactor })

        test('pages show their canvas pixel for pixel', async ({ page }) => {
            await open(page)
            const canvas = firstCanvas(page)
            await expect
                .poll(() => canvasOnScreen(canvas))
                .toMatch(pixelForPixel)
            // A transform could move the page by part of a pixel.
            const transforms = await canvas.evaluate((element) =>
                [
                    element.parentElement,
                    element.parentElement?.parentElement,
                ].map((part) => part && getComputedStyle(part).transform),
            )
            expect(transforms).toEqual(['none', 'none'])
        })
    })

test('page-width fills the width beyond 100% pixel for pixel', async ({
    page,
}) => {
    await open(page, 'zoom=page-width')
    const canvas = firstCanvas(page)
    await expect.poll(() => canvasOnScreen(canvas)).toMatch(pixelForPixel)
    const pane = preview(page).getByRole('region', { name: 'PDF pages' })
    const room = await pane.evaluate((element) => ({
        // The inset of 20 pixels on both sides stays free.
        width: element.clientWidth - 40,
        overflow: element.scrollWidth - element.clientWidth,
    }))
    const width = await canvas.evaluate(
        (element) => element.getBoundingClientRect().width,
    )
    expect(width).toBeGreaterThan(596)
    expect(room.width - width).toBeGreaterThanOrEqual(0)
    expect(room.width - width).toBeLessThanOrEqual(1)
    expect(room.overflow).toBe(0)
})

test('a click reports the id and the data attributes', async ({ page }) => {
    await open(page)
    await preview(page).getByText('Thank you').click()
    expect(await chosen(page)).toMatchObject({
        id: 'note',
        dataset: { field: 'note' },
        page: 0,
    })
    await preview(page).getByText('Service 3').click()
    expect(await chosen(page)).toMatchObject({ dataset: { line: '3' } })
    // Selecting text is not a click.
    const customer = preview(page).getByText('Example Ltd')
    await customer.dblclick()
    expect(
        await page.evaluate(() => getSelection()?.toString().trim()),
    ).not.toBe('')
})

test('elements are reachable with the keyboard', async ({ page }) => {
    await open(page)
    const elements = preview(page).getByRole('group', {
        name: 'Elements on page 1',
    })
    await expect(elements.getByRole('button')).toHaveCount(6)
    await elements.getByRole('button', { name: 'Example Ltd' }).focus()
    await page.keyboard.press('ArrowDown')
    await expect(
        elements.getByRole('button', { name: 'Thank you' }),
    ).toBeFocused()
    await page.keyboard.press('Enter')
    expect(await chosen(page)).toMatchObject({ id: 'note' })
    // One tab stop per page, like in a toolbar.
    await expect(elements.locator('[tabindex="0"]')).toHaveCount(1)
})

function setItems(page: Page, items: number): Promise<void> {
    return page.getByLabel('Items').evaluate((element, value) => {
        const input = element as HTMLInputElement
        const { set } = Object.getOwnPropertyDescriptor(
            HTMLInputElement.prototype,
            'value',
        )!
        set!.call(input, String(value))
        input.dispatchEvent(new Event('input', { bubbles: true }))
    }, items)
}

for (const [name, query] of [
    ['the preview', ''],
    ['the viewer of a document', '&viewer'],
])
    test(`${name} keeps the reading position when the document changes`, async ({
        page,
    }) => {
        await open(page, `items=150${query}`)
        const scroller = page.getByRole('region', { name: 'PDF pages' })
        const line = preview(page).getByText('Service 60', { exact: true })
        await scroller.evaluate((element) => element.scrollTo(0, 1000))
        await line.hover()
        function place() {
            return line.evaluate(
                (element) => element.getBoundingClientRect().top,
            )
        }
        const top = await place()
        function position() {
            return scroller.evaluate((element) => element.scrollTop)
        }
        expect(await position()).not.toBe(0)
        await setItems(page, 220)
        await expect(preview(page)).toContainText('of 5')
        expect(Math.abs((await place()) - top)).toBeLessThan(2)
        // The page of the reader disappears: the last one that is left.
        await setItems(page, 4)
        await expect(pageText(page)).toContainText('of 1')
        await expect.poll(position).toBeLessThan(1000)
        await expect(pageText(page)).toBeVisible()
    })

test('toolbar, search and sidebar load on demand', async ({ page }) => {
    const scripts: string[] = []
    page.on('request', (request) => {
        if (request.url().endsWith('.js')) scripts.push(request.url())
    })
    await open(page)
    expect(scripts.some((url) => url.includes('ViewerToolbar'))).toBe(false)
    await open(page, 'tools&items=150')
    expect(scripts.some((url) => url.includes('ViewerToolbar'))).toBe(true)
    await page.getByRole('button', { name: 'Search PDF' }).click()
    // The field arrives after the click and takes the keyboard.
    await expect(page.getByRole('searchbox')).toBeFocused()
    await page.keyboard.type('Service 140')
    await expect(preview(page).getByText('1 of 1')).toBeVisible()
    // The result stays when the document changes.
    await page.getByLabel('Customer').fill('Someone else')
    await expect(preview(page).getByText('1 of 1')).toBeVisible()
})

test('a tool that cannot load leaves the page alone and can come later', async ({
    page,
}) => {
    let isMissing = true
    await page.route('**/ViewerSearchBar*.js', (route) =>
        isMissing ? route.abort() : route.continue(),
    )
    await open(page, 'tools')
    const search = page.getByRole('button', { name: 'Search PDF' })
    await search.click()
    await expect(page.getByTestId('error')).not.toBeEmpty()
    await page.getByLabel('Customer').fill('Still here')
    await expect(pageText(page)).toContainText('Still here')
    isMissing = false
    await page.reload()
    await search.click()
    await expect(page.getByRole('searchbox')).toBeFocused()
})

test('a download is the PDF of the shown pages', async ({ page }) => {
    await open(page, 'tools')
    await page.getByLabel('Customer').fill('Final customer')
    await expect(pageText(page)).toContainText('Final customer')
    const started = page.waitForEvent('download')
    await page.getByRole('button', { name: 'Download PDF' }).click()
    const download = await started
    expect(download.suggestedFilename()).toBe('invoice.pdf')
    const chunks: Buffer[] = []
    for await (const chunk of await download.createReadStream())
        chunks.push(chunk as Buffer)
    const bytes = Buffer.concat(chunks)
    expect(bytes.subarray(0, 5).toString()).toBe('%PDF-')
    const text = await page.evaluate(
        async (data) => {
            const file = await window.openViewerCore(new Uint8Array(data))
            const content = await file.getPageContent(0)
            file.close()
            return content.text.map((run) => run.text).join(' ')
        },
        [...bytes],
    )
    expect(text).toContain('Final customer')
    expect(text).not.toContain('data-')
})
