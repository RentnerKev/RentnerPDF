import { expect, type Locator, type Page } from '@playwright/test'

// The playground page as the end-to-end tests drive it.

export function summary(page: Page): Locator {
    return page.getByTestId('render-summary')
}

export function preview(page: Page): Locator {
    return page.getByRole('img', { name: 'Page 1', exact: true })
}

export function download(page: Page): Locator {
    return page.getByRole('link', { name: 'Download PDF' })
}

export function problems(page: Page): Locator {
    return page.getByRole('region', { name: 'Problems' })
}

export async function choose(
    page: Page,
    name: string,
    option: string,
): Promise<void> {
    const picker = page.getByRole('combobox', { name, exact: true })
    await picker.click()
    await page
        .getByRole('listbox', { name, exact: true })
        .getByRole('option', { name: option, exact: true })
        .click()
    await expect(picker).toHaveAttribute('aria-expanded', 'false')
    await expect(picker).toHaveText(option)
}

function content(page: Page): Locator {
    return page.locator('.cm-content')
}

/** A source file as lines, and the line number (from 1) of a marked line. */
export function sourceOf(lines: readonly string[]) {
    return {
        text: lines.join('\n'),
        line: (marker: string): number =>
            lines.findIndex((line) => line.includes(marker)) + 1,
    }
}

/** The editor's text, line by line. */
export async function editorText(page: Page): Promise<string> {
    return (await page.locator('.cm-line').allTextContents()).join('\n')
}

/** The line number of the editor's cursor. */
export function cursorLine(page: Page): Locator {
    return page.locator('.cm-lineNumbers .cm-activeLineGutter')
}

/** Waits for a rendered PDF in the preview. */
export async function expectRendered(page: Page): Promise<void> {
    await expect(summary(page)).toHaveText(/^Rendered · \d+ pages? ·/)
    await expect(download(page)).toHaveAttribute('href', /^blob:/)
    await expect(preview(page)).toBeVisible()
}

/** Replaces the editor's text as one input, like a paste. */
export async function replaceSource(page: Page, text: string): Promise<void> {
    await content(page).click()
    await page.keyboard.press('ControlOrMeta+A')
    await page.keyboard.insertText(text)
}

/** Clicks the location `label` in the problems panel. */
export async function revealProblem(page: Page, label: string): Promise<void> {
    await problems(page).getByRole('button', { name: label }).click()
}

/** Collects uncaught page errors; none may happen. */
export function trackPageErrors(page: Page): string[] {
    const errors: string[] = []
    page.on('pageerror', (error) => errors.push(error.message))
    return errors
}
