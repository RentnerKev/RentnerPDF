import { expect, test, type Page } from '@playwright/test'

async function openStyleFixture(page: Page) {
    await page.setViewportSize({ width: 1500, height: 760 })
    await page.goto('/viewer-styles.html')
}

const transparent = 'rgba(0, 0, 0, 0)'

test('updates the provider theme without resetting the document or other viewers', async ({
    page,
}) => {
    await openStyleFixture(page)
    const viewer = page.getByRole('region', { name: 'Custom viewer' })
    const other = page.getByRole('region', { name: 'Default viewer' })
    const theme = viewer.getByLabel('Theme', { exact: true })
    const number = viewer.getByLabel('Page number')
    await expect(theme).toHaveValue('dark')
    await viewer.getByRole('button', { name: 'Next page' }).click()
    await expect(number).toHaveValue('2')

    await page.getByRole('button', { name: 'Use light provider theme' }).click()
    await expect(theme).toHaveValue('light')
    await expect(viewer).toHaveAttribute('data-pdf-theme', 'light')
    await expect(number).toHaveValue('2')
    await expect(other).toHaveAttribute('data-pdf-theme', 'auto')
    await expect(other.getByLabel('Page number')).toHaveValue('1')
})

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

test('centers block-level SVG toolbar icons', async ({ page }) => {
    await openStyleFixture(page)
    const viewer = page.getByRole('region', { name: 'Custom viewer' })
    const toolbar = viewer.getByRole('group', { name: 'PDF toolbar' })
    // The centered toolbar moves when the page count arrives, so measure
    // once the document shows its first page.
    await expect(
        viewer
            .getByRole('region', { name: 'PDF pages' })
            .locator('[data-page-number="1"]')
            .getByRole('img', { name: 'Page 1', exact: true }),
    ).toBeInViewport()
    // The offset of the icon's center from the button's center, both read
    // in the same frame.
    const offset = async (name: string) => {
        const button = toolbar.getByRole('button', { name, exact: true })
        await expect(button.locator('[data-fixture-icon]')).toHaveCSS(
            'display',
            'block',
        )
        return button.evaluate((element, label) => {
            const icon = element.querySelector('[data-fixture-icon]')
            if (!icon) throw new Error(`${label} has no icon`)
            const outer = element.getBoundingClientRect()
            const inner = icon.getBoundingClientRect()
            return {
                name: label,
                x: inner.x + inner.width / 2 - (outer.x + outer.width / 2),
                y: inner.y + inner.height / 2 - (outer.y + outer.height / 2),
            }
        }, name)
    }
    // Square buttons as well as buttons with padding.
    const offsets = await Promise.all(
        [
            'Previous page',
            'Next page',
            'Zoom out',
            'Zoom in',
            'Download PDF',
        ].map(offset),
    )
    for (const { name, x, y } of offsets) {
        expect(Math.abs(x), name).toBeLessThanOrEqual(0.5)
        expect(Math.abs(y), name).toBeLessThanOrEqual(0.5)
    }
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
