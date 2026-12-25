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
    await expect(theme).toHaveText('Dark')
    await viewer.getByRole('button', { name: 'Next page' }).click()
    await expect(number).toHaveValue('2')

    await page.getByRole('button', { name: 'Use light provider theme' }).click()
    await expect(theme).toHaveText('Light')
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

async function expectCenteredIcons(page: Page, name: string, icons: string) {
    await openStyleFixture(page)
    const viewer = page.getByRole('region', { name })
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
    async function offset(label: string) {
        const button = toolbar.getByRole('button', {
            name: label,
            exact: true,
        })
        await expect(button.locator(icons)).toHaveCSS('display', 'block')
        const { x, y } = await button.evaluate((element, selector) => {
            const icon = element.querySelector(selector)
            if (!icon) throw new Error('The button has no icon')
            const outer = element.getBoundingClientRect()
            const inner = icon.getBoundingClientRect()
            return {
                x: inner.x + inner.width / 2 - (outer.x + outer.width / 2),
                y: inner.y + inner.height / 2 - (outer.y + outer.height / 2),
            }
        }, icons)
        return { label, x, y }
    }
    // Square buttons as well as buttons with padding.
    const offsets = await Promise.all(
        [
            'Previous page',
            'Next page',
            'Zoom out',
            'Zoom in',
            ...(name === 'Custom viewer' ? ['Download PDF'] : []),
        ].map(offset),
    )
    for (const { label, x, y } of offsets) {
        expect(Math.abs(x), label).toBeLessThanOrEqual(0.5)
        expect(Math.abs(y), label).toBeLessThanOrEqual(0.5)
    }
}

for (const [name, icons] of [
    ['Custom viewer', '[data-fixture-icon]'],
    // The built-in icons, also without the styles of the viewer.
    ['Default viewer', 'svg'],
    ['Unstyled viewer', 'svg'],
] as const)
    test(`centers the toolbar icons of the ${name}`, async ({ page }) => {
        await expectCenteredIcons(page, name, icons)
    })

test('takes the classes of an application for the options of a select', async ({
    page,
}) => {
    await openStyleFixture(page)
    const viewer = page.getByRole('region', { name: 'Custom viewer' })
    const theme = viewer.getByRole('combobox', { name: 'Theme' })
    await theme.click()
    const menu = viewer.getByRole('listbox', { name: 'Theme' })
    function option(name: string) {
        return menu.getByRole('option', { name })
    }
    await expect(menu).toHaveCSS('background-color', 'rgb(88, 28, 135)')
    await expect(option('Dark')).toHaveAttribute('aria-selected', 'true')
    await expect(option('Auto')).toHaveCSS('color', 'rgb(253, 224, 71)')

    // The option under the mouse and the one the keyboard is on are the same.
    await option('Auto').hover()
    await expect(option('Auto')).toHaveCSS(
        'background-color',
        'rgb(190, 24, 93)',
    )
    await theme.press('ArrowDown')
    await expect(option('Light')).toHaveCSS(
        'background-color',
        'rgb(190, 24, 93)',
    )
    await theme.press('Enter')
    await expect(menu).toBeHidden()
    await expect(theme).toHaveText('Light')
    await expect(theme).toBeFocused()
    await expect(viewer).toHaveAttribute('data-pdf-theme', 'light')
    await theme.press('Space')
    await expect(menu).toBeVisible()
    await theme.press('Space')
    await expect(menu).toBeHidden()
})

test('shows the menu of a select in full where the viewer cuts off its content', async ({
    page,
}) => {
    await openStyleFixture(page)
    const viewer = page.getByRole('region', { name: 'Default viewer' })
    // Lower than the toolbar with an open menu.
    await viewer.evaluate((element) => {
        element.style.height = '160px'
    })
    const layout = viewer.getByRole('combobox', { name: 'Page layout' })
    const { width } = (await layout.boundingBox())!
    await layout.click()
    const menu = viewer.getByRole('listbox', { name: 'Page layout' })
    const [button, list] = await Promise.all([
        layout.boundingBox(),
        menu.boundingBox(),
    ])
    expect(list!.x).toBeCloseTo(button!.x, 0)
    expect(list!.y).toBeCloseTo(button!.y + button!.height + 4, 0)
    expect(list!.width).toBeGreaterThanOrEqual(button!.width)
    // The toolbar can move without an event, as when the page count arrives.
    await viewer.evaluate((element) => {
        element.style.marginLeft = '40px'
    })
    await expect
        .poll(async () => (await menu.boundingBox())!.x)
        .toBeCloseTo((await layout.boundingBox())!.x, 0)
    expect((await layout.boundingBox())!.x).not.toBe(button!.x)
    await menu.getByRole('option', { name: 'Two-page spread' }).click()
    await expect(layout).toHaveText('Two-page spread')
    // Another choice does not move the other tools.
    expect((await layout.boundingBox())!.width).toBeCloseTo(width, 1)

    await layout.click()
    await expect(menu).toBeVisible()
    await viewer.getByLabel('Page number').click()
    await expect(menu).toBeHidden()

    // Below the window, it opens above its button.
    await layout.click()
    await page.setViewportSize({ width: 1500, height: 150 })
    await expect(menu).toBeHidden()
    await layout.click()
    const above = await menu.boundingBox()
    const bottom = above!.y + above!.height
    expect(bottom).toBeLessThanOrEqual((await layout.boundingBox())!.y)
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
