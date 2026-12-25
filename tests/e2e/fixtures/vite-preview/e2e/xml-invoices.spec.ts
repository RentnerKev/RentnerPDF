import { expect, test } from '@playwright/test'
import type { Checks } from '../src/checks/main.ts'

// The XML reader of the invoice data next to the DOMParser of the browser.

type Comparison = Awaited<ReturnType<Checks['xmlInvoices']>>

test('reads the invoice data as the DOMParser of the browser does', async ({
    page,
}) => {
    const errors: string[] = []
    page.on('pageerror', (error) => errors.push(error.message))
    await page.goto('/checks.html')
    await expect(page.locator('body')).toHaveAttribute('data-ready', 'true')
    const comparison: Comparison = await page.evaluate(() =>
        window.rentnerPdfChecks.xmlInvoices(),
    )
    expect(comparison.mismatches).toEqual([])
    expect(comparison.documents).toEqual([
        ...['RE-2026-0100', 'CN-2026-0101'].flatMap((number) =>
            ['factur-x', 'xrechnung-cii', 'xrechnung-ubl'].map((format) => ({
                name: `${number} ${format}`,
                status: 'ready',
                syntax:
                    format === 'xrechnung-ubl'
                        ? number.startsWith('CN')
                            ? 'ubl-credit-note'
                            : 'ubl-invoice'
                        : 'cii',
                number,
            })),
        ),
        {
            name: 'hand-written CII',
            status: 'ready',
            syntax: 'cii',
            number: 'CN-2026-0007',
        },
        {
            name: 'hand-written UBL',
            status: 'ready',
            syntax: 'ubl-credit-note',
            number: 'CN-2026-0008',
        },
    ])
    expect(comparison.values).toBeGreaterThan(400)
    // The invoices of the package are valid; the hand-written CII is of the
    // profile BASIC WL, and the hand-written UBL lacks most of an invoice.
    expect(
        comparison.validations.map(({ name, status }) => ({ name, status })),
    ).toEqual([
        ...['RE-2026-0100', 'CN-2026-0101'].flatMap((number) =>
            ['factur-x', 'xrechnung-cii', 'xrechnung-ubl'].map((format) => ({
                name: `${number} ${format}`,
                status: 'valid',
            })),
        ),
        { name: 'hand-written CII', status: 'not-validatable' },
        { name: 'hand-written UBL', status: 'invalid' },
    ])
    expect(comparison.validations.at(-1)!.errors).toContain('BR-07')
    // The reader refuses exactly what the browser cannot parse.
    for (const { xml, reader, domError } of comparison.refusals)
        expect({ xml, reader }).toEqual({
            xml,
            reader: domError ? 'unreadable' : 'unsupported',
        })
    expect(errors).toEqual([])
})
