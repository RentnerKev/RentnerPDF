import { expect, test, type Locator, type Page } from '@playwright/test'
import {
    button,
    canvas,
    choose,
    download,
    pdfFromObjects,
    stream,
} from './viewer-helpers.ts'

function letterPage(extra: string) {
    return `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Resources << /Font << /F 6 0 R >> >> /Contents 5 0 R ${extra} >>`
}

/** Two pages with the same three lines; the second one lies on its side. */
function letter(): Buffer {
    return pdfFromObjects([
        '<< /Type /Catalog /Pages 2 0 R >>',
        '<< /Type /Pages /Count 2 /Kids [3 0 R 4 0 R] >>',
        letterPage(''),
        letterPage('/Rotate 90'),
        stream(
            'BT /F 16 Tf 30 150 Td (The notice period is) Tj 0 -24 Td (three months to the end) Tj 0 -24 Td (of a quarter.) Tj ET',
        ),
        '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>',
    ])
}

function pages(page: Page) {
    return page.getByRole('region', { name: 'PDF pages' })
}
function onPage(page: Page, number: number) {
    return page.locator(`[data-page-number="${number}"]`)
}
function marks(page: Page, number: number) {
    return onPage(page, number).locator('[data-pdf-part="mark"]')
}
function line(page: Page, number: number, text: string) {
    return onPage(page, number).locator('[data-text-layer] > span', {
        hasText: text,
    })
}
function list(page: Page) {
    return page.getByRole('list', { name: 'Highlights and comments' })
}
function status(page: Page, text: string) {
    return expect(
        page.getByRole('status').filter({ hasText: text }),
    ).toBeVisible()
}

async function box(locator: Locator) {
    const found = await locator.boundingBox()
    if (!found) throw new Error('The element is not on the screen')
    return found
}

/** Drags from the start of one line to the end of another. */
async function selectLines(page: Page, from: Locator, to: Locator) {
    const ends = await Promise.all(
        [from, to].map((locator, index) =>
            locator.evaluate((node, isEnd) => {
                const text = node.firstChild!
                const { length } = node.textContent!
                function center(offset: number) {
                    const range = document.createRange()
                    range.setStart(text, offset)
                    range.setEnd(text, offset + 1)
                    const { x, y, width, height } =
                        range.getBoundingClientRect()
                    return { x: x + width / 2, y: y + height / 2 }
                }
                // Close to the outer edge of the letter, also on its side.
                const outer = center(isEnd ? length - 1 : 0)
                const inner = center(isEnd ? length - 2 : 1)
                return {
                    x: outer.x + (outer.x - inner.x) * 0.4,
                    y: outer.y + (outer.y - inner.y) * 0.4,
                }
            }, index === 1),
        ),
    )
    await page.mouse.move(ends[0]!.x, ends[0]!.y)
    await page.mouse.down()
    await page.mouse.move(ends[1]!.x, ends[1]!.y, { steps: 8 })
    await page.mouse.up()
}

/** Checks that the marks lie on these lines of text, as the reader sees it. */
async function expectMarks(page: Page, number: number, texts: string[]) {
    await expect(marks(page, number)).toHaveCount(texts.length)
    const places = await Promise.all(
        texts.map(async (text, index) => ({
            text,
            mark: await box(marks(page, number).nth(index)),
            target: await box(line(page, number, text)),
        })),
    )
    for (const { text, mark, target } of places)
        for (const key of ['x', 'y', 'width', 'height'] as const)
            expect(
                Math.abs(mark[key] - target[key]),
                `${text} ${key}`,
            ).toBeLessThan(4)
}

/** What is in the PDF: the comments and the color at points of a page. */
async function readPdf(
    page: Page,
    pdf: Buffer,
    pageIndex: number,
    points: readonly (readonly [number, number])[],
) {
    return page.evaluate(
        async ([data, index, places]) => {
            const opened = await window.openViewerCore(new Uint8Array(data))
            try {
                const { comments = [] } = await opened.getPageContent(index)
                const { rgba, width } = await opened.renderPage(index)
                return {
                    comments: comments.map(({ text, x, y }) => ({
                        text,
                        x,
                        y,
                    })),
                    colors: places.map(([x, y]) =>
                        Array.from(
                            rgba.subarray(
                                (Math.round(y) * width + Math.round(x)) * 4,
                                (Math.round(y) * width + Math.round(x)) * 4 + 3,
                            ),
                        ).join(' '),
                    ),
                }
            } finally {
                opened.close()
            }
        },
        [Array.from(pdf), pageIndex, points] as const,
    )
}

const yellow = '255 222 77'
const white = '255 255 255'

test.beforeEach(async ({ page }) => {
    await page.goto('/viewer.html?mode=sources')
    await choose(page, letter())
    await expect(canvas(page, 1)).toBeInViewport()
    await expect(line(page, 1, 'of a quarter.')).toBeVisible()
})

test('marks several lines that stay marked when the reader zooms and turns the page', async ({
    page,
}) => {
    const lines = ['The notice period is', 'three months to the end']
    await selectLines(page, line(page, 1, lines[0]!), line(page, 1, lines[1]!))
    await page.keyboard.press('h')
    await expectMarks(page, 1, lines)
    await page.keyboard.press('r')
    await expectMarks(page, 1, lines)
    await page.keyboard.press('+')
    await expectMarks(page, 1, lines)

    // The second page is on its side in the file, and now on the screen too.
    await page.keyboard.press('PageDown')
    const turned = lines.map((text) => line(page, 2, text))
    await expect(turned[1]!).toBeInViewport()
    await selectLines(page, turned[0]!, turned[1]!)
    await page.keyboard.press('h')
    await expectMarks(page, 2, lines)
    await page.keyboard.press('b')
    await button(page, 'Comments').click()
    await expect(list(page).getByRole('listitem')).toHaveCount(2)
    await expect(list(page)).toContainText(
        'The notice period is three months to the end',
    )

    const pdf = await download(page)
    // The margin, then a space in each of the three lines.
    const places = [
        [25, 45],
        [60, 45],
        [68, 69],
        [45, 93],
    ] as const
    const colors = [white, yellow, yellow, white]
    expect((await readPdf(page, pdf, 0, places)).colors).toEqual(colors)
    const turnedPlaces = places.map(([x, y]) => [200 - y, x] as const)
    expect((await readPdf(page, pdf, 1, turnedPlaces)).colors).toEqual(colors)

    await button(page, 'Remove highlight on page 1').click()
    await expect(marks(page, 1)).toHaveCount(0)
    await expectMarks(page, 2, lines)
    await status(page, 'Removed the highlight on page 1')
    await expect(button(page, 'Add a comment')).toBeFocused()
})

test('adds, writes, moves and removes comments with the keyboard', async ({
    page,
}) => {
    await pages(page).press('c')
    const field = page.getByRole('textbox', { name: 'Comment on page 1' })
    await expect(field).toBeFocused()
    await page.keyboard.type('Check this <b>date</b>')
    await page.keyboard.press('Enter')
    await page.keyboard.type('€ 12,50')
    const marker = page.getByRole('button', { name: /^Comment: Check this/ })
    await marker.focus()
    await marker.press('ArrowRight')
    await marker.press('Shift+ArrowDown')
    await marker.press('Enter')
    await expect(field).toBeFocused()

    // A comment for the current match of the search.
    await pages(page).press('Control+f')
    await page.getByRole('searchbox').fill('quarter')
    await expect(page.locator('mark[data-current="true"]')).toBeVisible()
    await pages(page).press('h')
    await expect(marks(page, 1)).toHaveCount(1)
    await pages(page).press('c')
    await expect(field).toHaveCount(2)
    await page.keyboard.type('Which one?')

    const pdf = await download(page)
    const { comments } = await readPdf(page, pdf, 0, [])
    expect(comments).toEqual([
        { text: 'Check this <b>date</b>\n€ 12,50', x: 16, y: 32 },
        { text: 'Which one?', x: expect.any(Number), y: expect.any(Number) },
    ])

    await marker.press('Delete')
    await expect(marker).toHaveCount(0)
    await expect(pages(page)).toBeFocused()
    await button(page, 'Remove highlight on page 1').press('Enter')
    await button(page, 'Remove comment on page 1').press('Enter')
    await status(page, 'Removed the comment on page 1')
    await expect(list(page).getByRole('listitem')).toHaveCount(0)
})

test('places a comment where the reader clicks, and shows it in the new file', async ({
    page,
}) => {
    await pages(page).press('r')
    await pages(page).press('b')
    await button(page, 'Comments').click()
    await button(page, 'Add a comment').click()
    await status(page, 'Click the place for the comment on a page')
    await page.keyboard.press('Escape')
    await status(page, 'No highlights or comments yet')

    await button(page, 'Add a comment').click()
    const sheet = await box(canvas(page, 1))
    // The page lies on its side: its left edge is at the top.
    await page.mouse.click(
        sheet.x + sheet.width * 0.25,
        sheet.y + sheet.height * 0.8,
    )
    const field = page.getByRole('textbox', { name: 'Comment on page 1' })
    await expect(field).toBeFocused()
    await field.fill('Sign here')
    const marker = await box(button(page, 'Comment: Sign here'))
    expect(
        Math.abs(marker.x + marker.width / 2 - sheet.x - sheet.width * 0.25),
    ).toBeLessThan(2)
    expect(
        Math.abs(marker.y + marker.height / 2 - sheet.y - sheet.height * 0.8),
    ).toBeLessThan(2)

    const pdf = await download(page)
    const { comments } = await readPdf(page, pdf, 0, [])
    expect(comments).toHaveLength(1)
    // Firefox reports the place of a click in whole pixels.
    expect(Math.abs(comments[0]!.x - (300 * 0.8 - 10))).toBeLessThan(1.5)
    expect(Math.abs(comments[0]!.y - (200 * 0.75 - 10))).toBeLessThan(1.5)

    await choose(page, pdf)
    const note = page.getByRole('note', { name: 'Comment: Sign here' })
    await expect(note).toBeVisible()
    await expect(note).toHaveAttribute('title', 'Sign here')
    await status(page, 'No highlights or comments yet')
})
