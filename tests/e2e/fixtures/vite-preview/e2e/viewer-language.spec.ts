import { expect, test, type Locator, type Page } from '@playwright/test'
import { button, canvas, choose } from './viewer-helpers.ts'

// The German viewer. Its invoice tab is in viewer-invoice.spec.ts, an invoice
// XML file in viewer-xml-source.spec.ts.

/** Opens a PDF of the engine in the German viewer. */
async function openGerman(page: Page) {
    await page.goto('/viewer.html?mode=sources&language=de')
    await page.waitForFunction(() => 'createInteractionBytes' in window)
    const bytes = await page.evaluate(async () =>
        Array.from(await window.createInteractionBytes()),
    )
    await choose(page, Buffer.from(bytes))
    await expect(
        page.getByRole('img', { name: 'Seite 1', exact: true }),
    ).toBeVisible()
}

/** The accessible names and tooltips of all controls below an element. */
function labels(root: Locator) {
    return root
        .locator('button, input, select, [role], [title]')
        .evaluateAll((elements) =>
            elements.flatMap((element) => [
                element.getAttribute('aria-label') ?? '',
                element.getAttribute('title') ?? '',
                element.tagName === 'BUTTON' ? (element.textContent ?? '') : '',
            ]),
        )
}

/** Words of the English viewer that no German text has. */
const english =
    /\b(?:page|pages|zoom (?:in|out)|search|find|rotate|download|print|theme|close|next|previous|toggle|sidebar|comment|highlight|selected|move|add|file)\b/i

test('speaks German in the toolbar, the search and each sidebar tab', async ({
    page,
}) => {
    await openGerman(page)
    const viewer = page.locator('[data-pdf-part="root"]')
    await expect(viewer).toHaveAttribute('lang', 'de')
    await expect(viewer).toHaveAttribute('aria-label', 'PDF-Anzeige')
    await expect(
        page.getByRole('group', { name: 'PDF-Werkzeuge' }).getByRole('button'),
    ).toHaveText([
        'Seitenleiste',
        'Suchen',
        'Drehen',
        'Herunterladen',
        'Drucken',
        'Vollbild',
    ])
    await expect(page.getByLabel('Zoomstufe')).toHaveText(/^\d+\u00a0%$/)
    await expect(
        page.getByRole('combobox', { name: 'Seitenlayout' }),
    ).toContainText('Einzelseite')

    await button(page, 'PDF durchsuchen').click()
    const search = page.getByRole('searchbox', { name: 'Im Dokument suchen' })
    await search.fill('kein solcher Text')
    await expect(page.getByRole('status')).toContainText(['Keine Treffer'])
    await button(page, 'Suche schließen').click()

    await button(page, 'Seitenleiste ein- oder ausblenden').click()
    const sidebar = page.getByRole('complementary', {
        name: 'PDF-Seitenleiste',
    })
    const tabs = sidebar.getByRole('group', {
        name: 'Ansicht der Seitenleiste',
    })
    await expect(tabs.getByRole('button')).toHaveText([
        'Miniaturen',
        'Gliederung',
        'Kommentare',
        'Export',
    ])
    for (const [tab, text] of [
        ['Miniaturen', undefined],
        ['Gliederung', undefined],
        ['Kommentare', 'Noch keine Markierungen oder Kommentare'],
        ['Export', 'Alle Seiten exportieren'],
    ] as const) {
        // eslint-disable-next-line no-await-in-loop -- One tab after another.
        await tabs.getByRole('button', { name: tab, exact: true }).click()
        // eslint-disable-next-line no-await-in-loop -- As above.
        if (text) await expect(sidebar).toContainText(text)
        // eslint-disable-next-line no-await-in-loop -- As above.
        const names = await labels(viewer)
        expect(names.filter((name) => english.test(name))).toEqual([])
    }

    // A message that is on the screen, and one for a page.
    await sidebar.getByRole('option', { name: 'Seite 1', exact: true }).click()
    await expect(sidebar).toContainText('1 Seite exportieren')
    await button(page, 'Ausgewählte Seiten im Uhrzeigersinn drehen').click()
    await expect(sidebar.getByRole('status')).toContainText(
        'Seite 1 ist um 90° gedreht',
    )
})

test('fits the German texts into a phone and the sidebar', async ({ page }) => {
    await page.setViewportSize({ width: 375, height: 812 })
    await openGerman(page)
    const viewer = page.locator('[data-pdf-part="root"]')
    /** The parts whose content is wider than they are, or off the screen. */
    function cutOff() {
        return viewer.evaluate((root) =>
            [
                root,
                ...root.querySelectorAll(
                    '[data-pdf-part~="toolbar"], [data-pdf-part~="toolbar"] *, [data-pdf-part~="sidebar"], [data-pdf-part~="sidebar"] button, [data-pdf-part~="sidebar"] p',
                ),
            ]
                .filter((element) => {
                    const { left, right, width } =
                        element.getBoundingClientRect()
                    return (
                        width > 0 &&
                        (left < -0.5 ||
                            right > innerWidth + 0.5 ||
                            (element.tagName !== 'INPUT' &&
                                element.scrollWidth > element.clientWidth + 1 &&
                                getComputedStyle(element).display !== 'inline'))
                    )
                })
                .map(
                    (element) =>
                        element.getAttribute('data-pdf-part') ??
                        element.tagName,
                ),
        )
    }
    expect(await cutOff()).toEqual([])
    await button(page, 'Seitenleiste ein- oder ausblenden').click()
    const sidebar = page.getByRole('complementary', {
        name: 'PDF-Seitenleiste',
    })
    for (const tab of ['Miniaturen', 'Gliederung', 'Kommentare', 'Export']) {
        // eslint-disable-next-line no-await-in-loop -- One tab after another.
        await sidebar.getByRole('button', { name: tab, exact: true }).click()
        // eslint-disable-next-line no-await-in-loop -- As above.
        expect([tab, await cutOff()]).toEqual([tab, []])
    }
})

test('keeps the English viewer without a language', async ({ page }) => {
    await page.goto('/viewer.html')
    await expect(canvas(page, 1)).toBeVisible()
    const viewer = page.locator('[data-pdf-part="root"]')
    expect(await viewer.getAttribute('lang')).toBeNull()
    await expect(viewer).toHaveAttribute('aria-label', 'PDF viewer')
})
