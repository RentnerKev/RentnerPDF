import { expect, test } from '@playwright/test'
import {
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
    const picker = page.getByRole('combobox', { name: 'Preview' })
    await picker.selectOption('browser')
    await expect(page.locator('iframe[title="PDF preview"]')).toHaveAttribute(
        'src',
        src,
    )
    await picker.selectOption('viewer')
    await expect(preview(page)).toBeVisible()
    await expect(summary(page)).toContainText('wasm')
    await expect(problems(page)).toContainText('No errors, warnings')
    expect(errors).toEqual([])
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

test('edits the fillable example and switches to the viewer export', async ({
    page,
}) => {
    await page
        .getByRole('combobox', { name: 'Document' })
        .selectOption('example:form')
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
    await page.getByLabel('Theme', { exact: true }).selectOption('dark')
    const picker = page.getByRole('combobox', { name: 'Preview' })
    await picker.selectOption('browser')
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
    await picker.selectOption('viewer')
    await expect(frame).toHaveCount(0)
    await expect(name).toHaveValue('Sam')
    await expect(page.getByLabel('Include printed materials')).toBeChecked()
    await expect(page.getByLabel('Theme', { exact: true })).toHaveValue('dark')
    await expect(download(page)).toHaveCount(0)
    await page
        .getByRole('combobox', { name: 'Document' })
        .selectOption('example:invoice')
    await expect(download(page)).toBeVisible()
    await expect(name).toHaveCount(0)
})
