import { expect, test } from '@playwright/test'
import {
    choose,
    cursorLine,
    download,
    editorText,
    expectRendered,
    preview,
    problems,
    replaceSource,
    revealProblem,
    sourceOf,
    summary,
    trackPageErrors,
} from './playground.ts'

// The static build below a subpath, served by a plain file server: the
// editor's TSX is transpiled in the browser and rendered by the
// WebAssembly engine in a worker; problems name the editor's lines and
// move the cursor there.

const header = [
    "import { Document, Image, Page, Text } from '@rentnerkev/pdf'",
    '',
]

test.beforeEach(async ({ page }) => {
    await page.goto('./')
    await expectRendered(page)
})

test('renders the first example from static files', async ({ page }) => {
    const errors = trackPageErrors(page)
    const src = (await download(page).getAttribute('href')) ?? ''
    const head = await page.evaluate(async (url) => {
        const bytes = new Uint8Array(await (await fetch(url)).arrayBuffer())
        return new TextDecoder().decode(bytes.subarray(0, 5))
    }, src)
    expect(head).toBe('%PDF-')
    await choose(page, 'Preview', 'Browser')
    await expect(page.locator('iframe[title="PDF preview"]')).toHaveAttribute(
        'src',
        src,
    )
    await choose(page, 'Preview', 'RentnerPDF')
    await expect(preview(page)).toBeVisible()
    await expect(summary(page)).toContainText('wasm')
    await expect(problems(page)).toContainText('No errors, warnings')
    expect(errors).toEqual([])
})

test('shows accessible tooltips on both toolbars and hides them while choosing', async ({
    page,
}) => {
    const viewer = page.getByRole('region', { name: 'PDF preview' })
    const tooltip = page.getByRole('tooltip')
    await expect(page.locator('header [title]')).toHaveCount(0)
    await expect(viewer.locator('[title]')).toHaveCount(0)

    const reset = page.getByRole('button', { name: 'Reset example' })
    await expect(reset).toBeDisabled()
    await reset.hover()
    await expect(tooltip).toHaveText('Reset example')
    await page.getByRole('combobox', { name: 'Preview' }).hover()
    await expect(tooltip).toHaveText('Preview · RentnerPDF')
    await page.keyboard.press('Escape')
    await expect(tooltip).toHaveCount(0)

    const documents = page.getByRole('combobox', { name: 'Document' })
    await documents.focus()
    await expect(tooltip).toHaveText('Document · Invoice (JSX)')
    await expect(documents).toHaveAccessibleDescription(
        'Document · Invoice (JSX)',
    )
    await documents.press('Enter')
    await expect(page.getByRole('listbox')).toBeVisible()
    await expect(tooltip).toHaveCount(0)
    await page.keyboard.press('Escape')

    const search = viewer.getByRole('button', { name: 'Search PDF' })
    await search.focus()
    await expect(tooltip).toContainText('Search PDF')
    await expect(tooltip.locator('kbd')).toHaveText('Ctrl+F')
    await expect(search).toHaveAttribute(
        'aria-describedby',
        (await tooltip.getAttribute('id')) ?? '',
    )
    await search.press('Escape')
    await expect(tooltip).toHaveCount(0)
    await expect(search).toBeFocused()
    await expect(search).not.toHaveAttribute('aria-describedby')

    const layout = viewer.getByRole('combobox', { name: 'Page layout' })
    await layout.hover()
    await expect(tooltip).toHaveText('Page layout · Single page')
    await layout.click()
    await expect(viewer.getByRole('listbox')).toBeVisible()
    await expect(tooltip).toHaveCount(0)
})

test('navigates grouped toolbar choices and cancels without changing the document', async ({
    page,
}) => {
    const documents = page.getByRole('combobox', { name: 'Document' })
    await documents.press('Enter')
    const examples = page.getByRole('group', { name: 'Examples' })
    await expect(examples.getByRole('option', { selected: true })).toHaveText(
        'Invoice (JSX)',
    )
    await page.keyboard.press('End')
    await expect(
        examples.getByRole('option', { name: 'Factories (no JSX)' }),
    ).toBeFocused()
    await page.keyboard.press('Escape')
    await expect(documents).toBeFocused()
    await expect(documents).toHaveText('Invoice (JSX)')
    await expect(examples).toHaveCount(0)
    await choose(page, 'Document', 'Report with page templates')
    await expect(page.getByText('report.tsx', { exact: true })).toBeVisible()
    await expectRendered(page)
})

test('uses the viewer selectors in fullscreen and keeps their shortcuts local', async ({
    page,
}) => {
    const viewer = page.getByRole('region', { name: 'PDF preview' })
    const fullscreen = viewer.getByRole('button', { name: 'Enter fullscreen' })
    await fullscreen.click()
    const exit = viewer.getByRole('button', { name: 'Exit fullscreen' })
    await expect(exit).toBeVisible()
    await choose(page, 'Page layout', 'Two-page spread')
    await expect(viewer).toHaveAttribute('data-pdf-page-mode', 'spread')
    const theme = viewer.getByRole('combobox', { name: 'Theme' })
    await page.keyboard.press('Tab')
    await expect(theme).toBeFocused()
    await expect(viewer.getByRole('tooltip')).toHaveText('Theme · Auto')
    await theme.press('Enter')
    await expect(viewer.getByRole('listbox', { name: 'Theme' })).toBeVisible()
    await expect(viewer.getByRole('tooltip')).toHaveCount(0)
    await page.keyboard.press('End')
    await page.keyboard.press('Enter')
    await expect(viewer).toHaveAttribute('data-pdf-theme', 'dark')
    await expect(theme).toBeFocused()
    await theme.press('b')
    await expect(
        viewer.getByRole('button', { name: 'Toggle sidebar' }),
    ).toHaveAttribute('aria-expanded', 'false')
    await page.keyboard.press('Shift+Tab')
    await expect(viewer.getByRole('tooltip')).toHaveText(
        'Page layout · Two-page spread',
    )
    await theme.hover()
    await expect(viewer.getByRole('tooltip')).toHaveText('Theme · Dark')
    await exit.click()
    await expect(fullscreen).toBeVisible()
})

test('themes the viewer and searches the invoice in dark mode', async ({
    page,
}) => {
    await page.emulateMedia({ colorScheme: 'light' })
    const viewer = page.getByRole('region', { name: 'PDF preview' })
    const toolbar = viewer.getByRole('group', { name: 'PDF toolbar' })
    await expect(toolbar).toHaveCSS('background-color', 'rgb(255, 255, 255)')
    await expect(viewer).toHaveCSS('border-radius', '0px')
    await expect(
        toolbar.getByRole('button', { name: 'Download PDF' }),
    ).toHaveCount(0)

    await page.emulateMedia({ colorScheme: 'dark' })
    await expect(toolbar).not.toHaveCSS(
        'background-color',
        'rgb(255, 255, 255)',
    )
    await toolbar.getByRole('button', { name: 'Search PDF' }).click()
    await viewer
        .getByRole('searchbox', { name: 'Find in document' })
        .fill('Invoice')
    await expect(
        viewer.locator('mark[data-current="true"]').first(),
    ).toBeVisible()
    await viewer.getByRole('button', { name: 'Next match' }).hover()
    await expect(page.getByRole('tooltip').locator('kbd')).toHaveText('F3')
})

test('syntax errors point at the line and column', async ({ page }) => {
    const document = sourceOf([
        ...header,
        'const = 1 // syntax error',
        'export default <Document />',
    ])
    await replaceSource(page, document.text)
    const line = document.line('syntax error')
    const label = `invoice.tsx:${line}:7`
    await expect(problems(page)).toContainText('Syntax error')
    await problems(page).getByRole('button', { name: label }).hover()
    await expect(page.getByRole('tooltip')).toHaveText('Show in the editor')
    await revealProblem(page, label)
    await expect(cursorLine(page)).toHaveText(String(line))
    await expect(page.locator('.cm-lintRange-error')).toHaveCount(1)
})

test('engine errors point at the JSX element', async ({ page }) => {
    const document = sourceOf([
        ...header,
        'export default (',
        '    <Document>',
        '        <Page>',
        '            <Text>Logo</Text>',
        '            <Image src={new Uint8Array([1, 2, 3])} /> {/* broken */}',
        '        </Page>',
        '    </Document>',
        ')',
    ])
    await replaceSource(page, document.text)
    await expect(problems(page)).toContainText('UNSUPPORTED_IMAGE')
    const line = document.line('broken')
    await revealProblem(page, `invoice.tsx:${line}`)
    await expect(cursorLine(page)).toHaveText(String(line))
    // The last PDF stays while the new source fails.
    await expect(preview(page)).toBeVisible()
})

test('thrown errors point at the line that threw', async ({ page }) => {
    const document = sourceOf([
        ...header,
        'function Total(): never {',
        "    throw new Error('No total yet') // throws",
        '}',
        '',
        'export default (',
        '    <Document>',
        '        <Page>',
        '            <Total />',
        '        </Page>',
        '    </Document>',
        ')',
    ])
    await replaceSource(page, document.text)
    await expect(problems(page)).toContainText('No total yet')
    const line = document.line('throws')
    await revealProblem(page, `invoice.tsx:${line}`)
    await expect(cursorLine(page)).toHaveText(String(line))
})

test('warnings point at the element and the PDF still renders', async ({
    page,
}) => {
    const document = sourceOf([
        ...header,
        'export default (',
        '    <Document>',
        '        <Page>',
        '            <Text className="p-4 not-a-utility">Hello</Text>',
        '        </Page>',
        '    </Document>',
        ')',
    ])
    await replaceSource(page, document.text)
    await expect(problems(page)).toContainText('UNKNOWN_CLASS')
    await expectRendered(page)
    const line = document.line('not-a-utility')
    await revealProblem(page, `invoice.tsx:${line}`)
    await expect(cursorLine(page)).toHaveText(String(line))
})

test('completes package exports and imports them', async ({ page }) => {
    await replaceSource(
        page,
        "import { Document } from '@rentnerkev/pdf'\n\nexport default <Document>",
    )
    await page.keyboard.type('<Pag')
    const option = page.locator('.cm-tooltip-autocomplete li').filter({
        has: page.locator('.cm-completionLabel', { hasText: /^Page$/ }),
    })
    await expect(option).toBeVisible()
    await expect(option).toContainText('component')
    await option.click()
    await expect
        .poll(() => editorText(page))
        .toBe(
            "import { Document, Page } from '@rentnerkev/pdf'\n\nexport default <Document><Page",
        )
})

test('exports pages from the sidebar of the viewer', async ({ page }) => {
    await page.getByRole('button', { name: 'Toggle sidebar' }).click()
    await page.getByRole('button', { name: 'Export', exact: true }).click()
    const [file] = await Promise.all([
        page.waitForEvent('download'),
        page.getByRole('button', { name: 'Export all pages' }).click(),
    ])
    expect(file.suggestedFilename()).toMatch(/-pages\.pdf$/)
    const chunks: Buffer[] = []
    for await (const chunk of await file.createReadStream())
        chunks.push(chunk as Buffer)
    expect(Buffer.concat(chunks).subarray(0, 5).toString()).toBe('%PDF-')
})

test('edits the fillable example and switches to the viewer export', async ({
    page,
}) => {
    await choose(page, 'Document', 'Fillable form')
    const name = page.getByLabel('Participant name')
    await expect(name).toBeVisible()
    await name.fill('Sam')
    await page.getByLabel('Include printed materials').check()
    await expect(download(page)).toHaveCount(0)
    await expect(
        page.getByRole('button', { name: 'Download PDF' }),
    ).toBeEnabled()
    await page.getByRole('button', { name: 'Toggle sidebar' }).click()
    await page.getByRole('button', { name: 'Outline' }).click()
    await expect(
        page.getByRole('button', { name: 'Workshop registration' }),
    ).toBeVisible()
    await choose(page, 'Theme', 'Dark')
    await choose(page, 'Preview', 'Browser')
    const frame = page.locator('iframe[title="PDF preview"]')
    await expect(frame).toBeVisible()
    // The browser receives a snapshot containing the UTF-16BE field value "Sam".
    expect(
        await frame.evaluate(async (element: HTMLIFrameElement) =>
            (await (await fetch(element.src)).text()).includes(
                '<FEFF00530061006D>',
            ),
        ),
    ).toBe(true)
    await choose(page, 'Preview', 'RentnerPDF')
    await expect(frame).toHaveCount(0)
    await expect(name).toHaveValue('Sam')
    await expect(page.getByLabel('Include printed materials')).toBeChecked()
    await expect(page.getByRole('combobox', { name: 'Theme' })).toHaveText(
        'Dark',
    )
    await expect(download(page)).toHaveCount(0)
    await choose(page, 'Document', 'Invoice (JSX)')
    await expect(download(page)).toBeVisible()
    await expect(name).toHaveCount(0)
})
