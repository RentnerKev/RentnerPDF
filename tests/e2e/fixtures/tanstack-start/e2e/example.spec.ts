import { readFile } from 'node:fs/promises'
import { expect, type Locator, type Page, test } from '@playwright/test'

// The TanStack Start example: an existing PDF in the viewer, the live preview
// of an invoice, laid out by a server route or in a Web Worker, and
// e-invoices in the viewer. The Next.js example has the same pages and the
// same tests.

function region(page: Page, name: string): Locator {
    return page.getByRole('region', { name, exact: true })
}

/** The text layer of a page. */
function pageText(viewer: Locator, index = 0): Locator {
    return viewer.locator(`[data-page-number="${index + 1}"] [data-text-layer]`)
}

// A failed hydration and errors of the preview reach the console.
let errors: string[] = []
let requests: string[] = []

test.beforeEach(({ page }) => {
    errors = []
    requests = []
    page.on('pageerror', (error) => errors.push(String(error)))
    page.on('console', (message) => {
        if (message.type() === 'error') errors.push(message.text())
    })
    page.context().on('request', (request) => requests.push(request.url()))
})

test.afterEach(() => expect(errors).toEqual([]))

test('the viewer opens an existing PDF', async ({ page }) => {
    await page.goto('/viewer')
    const viewer = region(page, 'PDF viewer')
    await expect(viewer).toContainText('of 2')
    await expect(pageText(viewer)).toContainText('Invoice 2026-001')
    await viewer.getByRole('button', { name: 'Next page' }).click()
    await expect(pageText(viewer, 1)).toContainText('Total')
})

/** The verdict of the validation in the invoice view. */
function verdict(data: Locator, title = 'Validation'): Locator {
    return data
        .locator('section')
        .filter({
            has: data.page().getByRole('heading', { level: 3, name: title }),
        })
        .getByRole('status')
}

/** A button of the invoice, in the footer beside its panel. */
function invoiceButton(data: Locator, name: string): Locator {
    return data.locator('xpath=..').getByRole('button', { name, exact: true })
}

test('the viewer compares and validates the data of a Factur-X PDF', async ({
    page,
}) => {
    await page.goto('/e-invoice')
    await expect(pageText(region(page, 'PDF viewer'))).toContainText(
        'Rechnung RE-2026-0042',
    )
    const data = region(page, 'Invoice data')
    await expect(
        data.getByRole('status').filter({ hasText: 'matching' }),
    ).toHaveText('15 matching')
    await expect(verdict(data)).toHaveText('Valid: no errors or warnings.')
})

test('the viewer shows an XRechnung in German and saves it as a PDF', async ({
    page,
}) => {
    await page.goto('/xrechnung')
    const data = region(page, 'Rechnungsdaten')
    await expect(data.locator('dl > div').first()).toHaveText(
        'RechnungsnummerRE-2026-0042',
    )
    await expect(verdict(data, 'Prüfung')).toHaveText(
        'Gültig: keine Fehler oder Warnungen.',
    )

    const downloading = page.waitForEvent('download')
    await invoiceButton(data, 'PDF herunterladen').click()
    const download = await downloading
    expect(download.suggestedFilename()).toBe('xrechnung.pdf')
    const pdf = await readFile(await download.path())
    expect(pdf.subarray(0, 5).toString()).toBe('%PDF-')
})

for (const { name, path, isLocal } of [
    { name: 'the server', path: '/editor', isLocal: false },
    { name: 'the browser', path: '/editor/local', isLocal: true },
])
    test(`the preview follows the form with pages from ${name}`, async ({
        page,
    }) => {
        await page.goto(path)
        const preview = region(page, 'PDF preview')
        await expect(pageText(preview)).toContainText('Example Ltd')

        const customer = page.getByRole('textbox', { name: 'Customer' })
        await customer.fill('')
        await customer.pressSequentially('Sample Company', { delay: 20 })
        await expect(pageText(preview)).toContainText('Sample Company')
        await page.getByLabel('Quantity').first().fill('2')
        await expect(pageText(preview)).toContainText('€1,245.00')

        // A click on the page finds the field behind it.
        await preview.getByText('Workstation setup').click()
        await expect(page.getByLabel('Item 2')).toBeFocused()

        const downloading = page.waitForEvent('download')
        await preview.getByRole('button', { name: 'Download PDF' }).click()
        const download = await downloading
        expect(download.suggestedFilename()).toBe('invoice-2026-001.pdf')
        const pdf = await readFile(await download.path())
        expect(pdf.subarray(0, 5).toString()).toBe('%PDF-')

        const usesServer = requests.some((url) =>
            url.endsWith('/api/invoice-preview'),
        )
        const loadsEngine = requests.some((url) => url.includes('.wasm'))
        expect({ usesServer, loadsEngine }).toEqual({
            usesServer: !isLocal,
            loadsEngine: isLocal,
        })
    })

test('the preview route rejects a draft above its limits', async ({
    request,
}) => {
    const item = { description: 'Service', quantity: 1, unitCents: 100 }
    function send(items: readonly object[]) {
        return request.post('/api/invoice-preview', {
            data: {
                draft: { number: '1', customer: 'Example Ltd', items },
                request: '',
            },
        })
    }
    expect((await send([item])).status()).toBe(200)
    const tooMany = Array.from({ length: 201 }, () => item)
    expect((await send(tooMany)).status()).toBe(400)
})
