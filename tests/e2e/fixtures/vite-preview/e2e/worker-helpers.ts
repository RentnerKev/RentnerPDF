// Steps that the browser tests of the worker checks page share.
import { expect, type Page, test } from '@playwright/test'
import type { Checks } from '../src/checks/main.ts'

/** Runs a check of checks.html in the page and returns its data. */
export function runCheck<Name extends keyof Checks>(
    page: Page,
    name: Name,
): Promise<Awaited<ReturnType<Checks[Name]>>> {
    return page.evaluate(
        (check) =>
            window.rentnerPdfChecks[check]() as Promise<
                Awaited<ReturnType<Checks[Name]>>
            >,
        name,
    )
}

/** Opens the checks page at `url` and waits for its checks. */
export async function openChecks(page: Page, url: string): Promise<void> {
    await page.goto(url)
    await expect(page.locator('body')).toHaveAttribute('data-ready', 'true')
}

/**
 * Opens checks.html before each test of the file and fails a test whose
 * page threw.
 */
export function openChecksPage(): void {
    const pageErrors = new WeakMap<Page, string[]>()
    test.beforeEach(async ({ page }) => {
        const errors: string[] = []
        pageErrors.set(page, errors)
        page.on('pageerror', (error) => errors.push(error.message))
        await openChecks(page, '/checks.html')
    })
    test.afterEach(({ page }) => {
        expect(pageErrors.get(page)).toEqual([])
    })
}
