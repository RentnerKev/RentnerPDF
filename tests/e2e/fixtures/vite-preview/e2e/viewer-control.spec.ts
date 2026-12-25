import { expect, test, type Page } from '@playwright/test'
import { button, choose, pdfFromObjects, stream } from './viewer-helpers.ts'

/** Pages with the text "Section 1", "Section 2" and so on. */
function sections(count: number): Buffer {
    const firstPage = 4
    const numbers = Array.from({ length: count }, (_, index) => index)
    return pdfFromObjects([
        '<< /Type /Catalog /Pages 2 0 R >>',
        `<< /Type /Pages /Count ${count} /Kids [${numbers.map((i) => `${firstPage + i} 0 R`).join(' ')}] >>`,
        '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>',
        ...numbers.map(
            (i) =>
                `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 500] /Resources << /Font << /F1 3 0 R >> >> /Contents ${firstPage + count + i} 0 R >>`,
        ),
        ...numbers.map((i) =>
            stream(`BT /F1 20 Tf 40 440 Td (Section ${i + 1}) Tj ET`),
        ),
    ])
}

function app(page: Page, name: 'page' | 'zoom' | 'reports') {
    return page.getByTestId(`app-${name}`)
}
function pageNumber(page: Page) {
    return page.getByLabel('Page number')
}
function viewport(page: Page) {
    return page.getByRole('region', { name: 'PDF pages' })
}

test.beforeEach(async ({ page }) => {
    await page.goto('/viewer.html?mode=sources&control')
    await choose(page, sections(6))
    await expect(pageNumber(page)).toHaveValue('2')
})

test('an app and the toolbar move through the same pages', async ({ page }) => {
    await expect(app(page, 'reports')).toHaveText('0')
    await button(page, 'Signatures').click()
    await expect(pageNumber(page)).toHaveValue('4')
    await expect(app(page, 'reports')).toHaveText('0')

    await button(page, 'Previous page').click()
    await expect(app(page, 'page')).toHaveText('3')
    await expect(app(page, 'reports')).toHaveText('1')

    // The answers of the app leave a scrolling reader alone.
    await viewport(page).hover()
    function top() {
        return viewport(page).evaluate((element) => element.scrollTop)
    }
    const before = await top()
    for (let step = 0; step < 5; step++) {
        // eslint-disable-next-line no-await-in-loop -- One wheel turn after another.
        await page.mouse.wheel(0, 120)
    }
    await expect.poll(top).toBe(before + 600)
    await expect(app(page, 'page')).toHaveText('4')
    await expect(pageNumber(page)).toHaveValue('4')

    await button(page, 'Page 99').click()
    await expect(pageNumber(page)).toHaveValue('6')
    await expect(app(page, 'page')).toHaveText('6')

    // A shorter document has no page 6.
    await choose(page, sections(3))
    await expect(pageNumber(page)).toHaveValue('3')
    await expect(app(page, 'page')).toHaveText('3')
})

test('an app and the toolbar share zoom and search', async ({ page }) => {
    const zoom = page.getByLabel('Zoom level')
    await button(page, 'Zoom in').click()
    await expect(app(page, 'zoom')).not.toHaveText('100%')
    await expect(zoom).toHaveText((await app(page, 'zoom').textContent()) ?? '')
    await button(page, 'Actual size').click()
    await expect(zoom).toHaveText('100%')
    await expect(pageNumber(page)).toHaveValue('2')

    const search = page.getByLabel('Find from the app')
    await search.pressSequentially('Section 5')
    await expect(search).toBeFocused()
    await expect(page.getByLabel('Find in document')).toHaveValue('Section 5')
    await expect(app(page, 'page')).toHaveText('5')
    await page.getByLabel('Find in document').fill('Section 3')
    await expect(search).toHaveValue('Section 3')
    await expect(app(page, 'page')).toHaveText('3')
    await button(page, 'Close search').click()
    await expect(search).toHaveValue('')
})
