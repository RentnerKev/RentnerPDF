import { expect, test, type Page } from '@playwright/test'
import {
    button,
    canvas,
    choose,
    download,
    pdfFromObjects,
    protectedPage,
    stream,
} from './viewer-helpers.ts'

const colors = {
    red: '1 0 0',
    green: '0 1 0',
    blue: '0 0 1',
    yellow: '1 1 0',
    cyan: '0 1 1',
} as const

function colorName(value: string) {
    return (
        Object.entries(colors).find(([, color]) => color === value)?.[0] ?? '-'
    )
}

/** Pages of growing width, each with a mark of its color at the top left. */
function markedPages(): Buffer {
    const names = Object.values(colors)
    const firstPage = 4
    const firstContent = firstPage + names.length
    return pdfFromObjects([
        '<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [3 0 R] >> >>',
        `<< /Type /Pages /Count ${names.length} /Kids [${names.map((_, i) => `${firstPage + i} 0 R`).join(' ')}] >>`,
        '<< /Type /Annot /Subtype /Widget /F 4 /FT /Tx /Rect [20 100 180 130] /T (contact) /TU (Contact) /V (Before) >>',
        ...names.map(
            (_, i) =>
                `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 ${200 + i * 20} 300] /Resources << >> /Contents ${firstContent + i} 0 R ${i === 0 ? '/Annots [3 0 R]' : ''} >>`,
        ),
        ...names.map((color) => stream(`${color} rg 0 260 40 40 re f`)),
    ])
}

function onePage(width: number, color: string): Buffer {
    return pdfFromObjects([
        '<< /Type /Catalog /Pages 2 0 R >>',
        '<< /Type /Pages /Count 1 /Kids [3 0 R] >>',
        `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 ${width} 300] /Resources << >> /Contents 4 0 R >>`,
        stream(`${color} rg 0 260 40 40 re f`),
    ])
}

/** The size of every page and the color of both upper corners. */
async function readPages(page: Page, pdf: Buffer) {
    const pages = await page.evaluate(async (data) => {
        const opened = await window.openViewerCore(new Uint8Array(data))
        try {
            return await Promise.all(
                Array.from({ length: opened.pageCount }, async (_, index) => {
                    const { rgba, width, height } =
                        await opened.renderPage(index)
                    function at(x: number) {
                        return Array.from(
                            rgba.subarray(
                                (5 * width + x) * 4,
                                (5 * width + x) * 4 + 3,
                            ),
                            (value) => value / 255,
                        ).join(' ')
                    }
                    return {
                        size: `${width}x${height}`,
                        left: at(5),
                        right: at(width - 6),
                    }
                }),
            )
        } finally {
            opened.close()
        }
    }, Array.from(pdf))
    return pages.map(({ size, left, right }) =>
        [size, colorName(left), colorName(right)].join(' '),
    )
}

function list(page: Page) {
    return page.getByRole('listbox', { name: 'Pages to export' })
}
function option(page: Page, name: string) {
    return page.getByRole('option', { name, exact: true })
}
function status(page: Page, text: string) {
    return expect(
        page.getByRole('status').filter({ hasText: text }),
    ).toBeVisible()
}

async function openExport(page: Page) {
    await choose(page, markedPages())
    await expect(canvas(page, 1)).toBeInViewport()
    await page.getByRole('region', { name: 'PDF pages' }).press('b')
    await button(page, 'Export').press('Enter')
    await expect(list(page)).toBeVisible()
}

test.beforeEach(async ({ page }) => {
    await page.goto('/viewer.html?mode=sources')
    await expect(page.getByLabel('PDF file')).toBeVisible()
})

test('selects a range, reorders and turns pages with the keyboard', async ({
    page,
}) => {
    await openExport(page)
    await status(page, 'No pages selected')
    await expect(button(page, 'Move selected pages up')).toBeDisabled()

    // Pages 2 and 3 go to the top and lie on their side; page 5 joins them.
    await list(page).press('ArrowDown')
    await list(page).press('Shift+ArrowDown')
    await status(page, '2 of 5 pages selected')
    await list(page).press('Alt+ArrowUp')
    await status(page, '2 pages moved up')
    await list(page).press('r')
    await expect(option(page, 'Page 2, turned by 90°')).toHaveAttribute(
        'aria-posinset',
        '1',
    )
    await list(page).press('End')
    await list(page).press('Space')
    await expect(option(page, 'Page 5')).toBeInViewport()
    await expect(option(page, 'Page 5')).toHaveAttribute(
        'aria-selected',
        'true',
    )
    const active = await list(page).getAttribute('aria-activedescendant')
    await expect(option(page, 'Page 5')).toHaveAttribute('id', active!)

    const [file] = await Promise.all([
        page.waitForEvent('download'),
        button(page, 'Export 3 pages').press('Enter'),
    ])
    expect(file.suggestedFilename()).toBe('source-pages.pdf')
    const exported = await download(page, 'Export 3 pages')
    expect(await readPages(page, exported)).toEqual([
        '300x220 - green',
        '300x240 - blue',
        '280x300 cyan -',
    ])

    // The view itself keeps every page, and the shortcuts stay separate.
    await expect(page.getByText('of 5', { exact: true })).toBeVisible()
    await list(page).press('Control+a')
    await status(page, '5 of 5 pages selected')
    await expect(button(page, 'Export all pages')).toBeEnabled()
    await list(page).press('Control+a')
    await status(page, 'No pages selected')
})

test('keeps the arrangement and filled fields while the sidebar is closed', async ({
    page,
}) => {
    await openExport(page)
    await page.getByLabel('Contact').fill('Müller')
    await option(page, 'Page 1').click()
    await option(page, 'Page 3').click({ modifiers: ['Shift'] })
    await option(page, 'Page 2').click()
    await status(page, '2 of 5 pages selected')
    await button(page, 'Move selected pages down').click()
    await status(page, '2 pages moved down')
    await button(page, 'Toggle sidebar').click()
    await button(page, 'Toggle sidebar').click()

    const exported = await download(page, 'Export 2 pages')
    expect(await readPages(page, exported)).toEqual([
        '200x300 red -',
        '240x300 blue -',
    ])
    const all = await list(page)
        .getByRole('option')
        .evaluateAll((options) =>
            options.map((element) => element.getAttribute('aria-label')),
        )
    expect(all.slice(0, 3)).toEqual(['Page 2', 'Page 1', 'Page 4'])

    // Another document starts over.
    await choose(page, exported)
    await expect(page.getByLabel('Contact')).toHaveValue('Müller')
    await status(page, 'No pages selected')
    const unchanged = await download(page, 'Export all pages')
    expect(await readPages(page, unchanged)).toEqual([
        '200x300 red -',
        '240x300 blue -',
    ])
})

function pdfFile(name: string, data: Buffer) {
    return {
        name,
        mimeType: 'application/pdf',
        buffer: data,
    }
}

test('merges other PDFs before and after the selected pages', async ({
    page,
}) => {
    const engines = new Set<string>()
    page.context().on('request', (request) => {
        const [engine] =
            /rentnerpdf_(?:browser|wasm_bg)/.exec(request.url()) ?? []
        if (engine !== undefined) engines.add(engine)
    })
    await openExport(page)
    const files = page.getByRole('list', { name: 'PDFs to merge' })
    function names() {
        return files.getByRole('listitem').locator('span')
    }
    await expect(files).toHaveCount(0)
    const cover = onePage(90, colors.yellow)
    const [picker] = await Promise.all([
        page.waitForEvent('filechooser'),
        button(page, 'Add PDFs').press('Enter'),
    ])
    expect(picker.isMultiple()).toBe(true)
    await picker.setFiles([
        pdfFile('terms.pdf', onePage(80, colors.green)),
        pdfFile('cover.pdf', cover),
    ])
    await status(page, '2 PDFs added')
    await expect(names()).toHaveText([
        'This document',
        'terms.pdf',
        'cover.pdf',
    ])

    // The button keeps the focus on the way to the top.
    await button(page, 'Move cover.pdf up').press('Enter')
    await status(page, 'cover.pdf is now number 2')
    await expect(button(page, 'Move cover.pdf up')).toBeFocused()
    await page.keyboard.press('Enter')
    await status(page, 'cover.pdf is now number 1')
    await expect(button(page, 'Move cover.pdf up')).toBeFocused()
    await page.keyboard.press('Enter')
    await expect(names()).toHaveText([
        'cover.pdf',
        'This document',
        'terms.pdf',
    ])
    await option(page, 'Page 3').click()

    const [file] = await Promise.all([
        page.waitForEvent('download'),
        button(page, 'Merge 3 PDFs').click(),
    ])
    expect(file.suggestedFilename()).toBe('source-merged.pdf')
    expect(await readPages(page, await download(page, 'Merge 3 PDFs'))).toEqual(
        ['90x300 yellow -', '240x300 blue -', '80x300 green -'],
    )
    // The larger engine is for servers and workers of the app.
    expect([...engines]).toEqual(['rentnerpdf_browser'])

    await button(page, 'Remove cover.pdf').press('Enter')
    await expect(button(page, 'Add PDFs')).toBeFocused()
    await button(page, 'Remove terms.pdf').click()
    await expect(files).toHaveCount(0)
    await expect(button(page, 'Export 1 page')).toBeEnabled()
})

test('names a PDF that cannot be merged', async ({ page }) => {
    await openExport(page)
    await page
        .getByLabel('PDFs to add')
        .setInputFiles(pdfFile('locked.pdf', protectedPage))
    await status(page, 'locked.pdf added')
    await button(page, 'Merge 2 PDFs').click()
    await status(
        page,
        'locked.pdf is damaged or encrypted and cannot be merged.',
    )
    await button(page, 'Remove locked.pdf').click()
    const exported = await download(page, 'Export all pages')
    expect(await readPages(page, exported)).toHaveLength(5)
})

test('shows a page of the list in the view', async ({ page }) => {
    await openExport(page)
    await list(page).press('End')
    await list(page).press('Enter')
    await expect(page.getByLabel('Page number')).toHaveValue('5')
    await option(page, 'Page 4').dblclick()
    await expect(page.getByLabel('Page number')).toHaveValue('4')
    await status(page, 'No pages selected')
})

test('explains why an encrypted PDF has no page export', async ({ page }) => {
    await choose(page, protectedPage)
    await page.getByLabel('PDF password').fill('viewer-test')
    await button(page, 'Unlock PDF').click()
    await expect(canvas(page, 1)).toBeVisible()
    await button(page, 'Toggle sidebar').click()
    await button(page, 'Export').click()
    await status(page, 'The pages of an encrypted PDF cannot be exported.')
    await expect(list(page)).toHaveCount(0)
})

test('leaves the tab out when downloads are off', async ({ page }) => {
    await page.goto('/viewer.html?mode=sources&toolbar=limited')
    await choose(page, markedPages())
    await expect(canvas(page, 1)).toBeInViewport()
    await button(page, 'Toggle sidebar').click()
    await expect(button(page, 'Outline')).toBeVisible()
    await expect(button(page, 'Export')).toHaveCount(0)
})
