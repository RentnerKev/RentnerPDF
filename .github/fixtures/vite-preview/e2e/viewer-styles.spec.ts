import { expect, test, type Page } from '@playwright/test'

async function openStyleFixture(page: Page) {
    await page.setViewportSize({ width: 1500, height: 760 })
    await page.goto('/viewer-styles.html')
}

const transparent = 'rgba(0, 0, 0, 0)'

test('applies per-part classes from a layered utility stylesheet', async ({
    page,
}) => {
    await openStyleFixture(page)
    const viewer = page.getByRole('region', { name: 'Custom viewer' })
    const toolbar = viewer.getByRole('group', { name: 'PDF toolbar' })
    const pane = viewer.getByRole('region', { name: 'PDF pages' })
    const first = pane.locator('[data-page-number="1"]')
    const canvas = first.getByRole('img', { name: 'Page 1', exact: true })
    const link = first.getByRole('link', { name: 'Go to page 2' })
    await expect(canvas).toBeInViewport()
    await Promise.all([
        expect(viewer).toHaveCSS('background-color', 'rgb(8, 47, 73)'),
        expect(viewer).toHaveCSS('border-radius', '20px'),
        expect(toolbar).toHaveCSS('background-color', 'rgb(34, 57, 78)'),
        expect(toolbar.getByRole('button', { name: 'Next page' })).toHaveCSS(
            'background-color',
            'rgb(190, 242, 100)',
        ),
        expect(toolbar.getByRole('button', { name: 'Download PDF' })).toHaveCSS(
            'background-color',
            'rgb(244, 114, 182)',
        ),
        expect(pane).toHaveCSS('background-color', 'rgb(16, 20, 32)'),
        expect(first).toHaveCSS('background-color', 'rgb(125, 211, 252)'),
        expect(canvas).toHaveCSS('opacity', '0.9'),
        expect(first.locator('[data-text-layer]')).toHaveCSS(
            'outline-color',
            'rgb(74, 54, 94)',
        ),
        expect(link).toHaveCSS('outline-color', 'rgb(22, 163, 74)'),
    ])

    await toolbar.getByRole('button', { name: 'Search PDF' }).click()
    const search = viewer.getByRole('searchbox', { name: 'Find in document' })
    await expect(search).toHaveCSS('background-color', 'rgb(254, 240, 138)')
    // Several matches on page one let us check both highlight styles.
    await search.fill('o')
    await expect(first.locator('mark[data-current="true"]')).toHaveCSS(
        'background-color',
        'rgb(250, 204, 21)',
    )
    await expect(
        first.locator('mark:not([data-current="true"])').first(),
    ).toHaveCSS('background-color', 'rgb(254, 205, 211)')
})

test('keeps selection, links and navigation with the default styling disabled', async ({
    page,
}) => {
    await openStyleFixture(page)
    const standard = page.getByRole('region', { name: 'Default viewer' })
    const viewer = page.getByRole('region', { name: 'Unstyled viewer' })
    const toolbar = viewer.getByRole('group', { name: 'PDF toolbar' })
    const pane = viewer.getByRole('region', { name: 'PDF pages' })
    const first = pane.locator('[data-page-number="1"]')
    await expect(
        first.getByRole('img', { name: 'Page 1', exact: true }),
    ).toBeInViewport()
    await expect(standard).not.toHaveCSS('background-color', transparent)
    await expect(viewer).toHaveCSS('background-color', transparent)
    await expect(toolbar).toHaveCSS('background-color', transparent)
    await expect(first).toHaveCSS('background-color', transparent)
    await expect(first).toHaveCSS('box-shadow', 'none')

    const token = first
        .locator('[data-text-layer]')
        .getByText('CopyToken42', { exact: true })
    await token.dblclick()
    await expect
        .poll(() => page.evaluate(() => getSelection()?.toString()))
        .toBe('CopyToken42')

    const number = toolbar.getByLabel('Page number')
    await first.getByRole('link', { name: 'Go to page 2' }).click()
    await expect(number).toHaveValue('2')
    await toolbar.getByRole('button', { name: 'Next page' }).click()
    await expect(number).toHaveValue('3')
    await expect(
        pane.getByRole('img', { name: 'Page 3', exact: true }),
    ).toBeInViewport()
})
