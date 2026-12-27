/** @jsxImportSource react */
import { expect, test } from 'bun:test'
import * as React from 'react'
import { readXmlInvoice } from '../../../../invoice/read-xml-invoice.ts'
import type { XmlInvoice } from '../../../../invoice/Types/xml-invoice.types.ts'
import { InvoiceView } from '../../../../react/Components/InvoiceView/InvoiceView.tsx'
import type { PdfViewerLanguage } from '../../../../react/Components/PdfViewer/Types/viewer-language.types.ts'
import { viewerParts } from '../../../../react/Components/PdfViewer/viewer-styles.ts'
import { fixture } from '../../../fixtures.ts'
import { fire, withReactRoot, type HostElement } from '../../client-root.ts'
import { markedGerman, unmarkedTexts } from '../../marked-language.ts'
import { manyLinesInvoice } from './many-lines.ts'

// React exposes act() in its development build.
const clientTest = test.skipIf(process.env.NODE_ENV === 'production')

async function invoiceOf(xml: string | Uint8Array): Promise<XmlInvoice> {
    const reading = await readXmlInvoice(xml)
    if (reading.status !== 'ready') throw new Error(JSON.stringify(reading))
    return reading.invoice
}

function creditNote() {
    return invoiceOf(fixture('e-invoices/all-fields-credit-note.cii.xml'))
}

function byTag(element: HostElement, tag: string) {
    return element.findAll(({ tagName }) => tagName === tag)
}

/** The text of each cell of the rows of a table body. */
function cells(table: HostElement) {
    return byTag(byTag(table, 'TBODY')[0]!, 'TR').map((row) =>
        row.children.map(({ textContent }) => textContent),
    )
}

async function withInvoiceView(
    invoice: XmlInvoice,
    run: (view: HostElement) => Promise<void>,
    language?: PdfViewerLanguage,
): Promise<void> {
    const errors: unknown[] = []
    await withReactRoot(async (root, container) => {
        await React.act(async () =>
            root.render(
                <InvoiceView
                    part={viewerParts({}, undefined, undefined, language)}
                    invoice={invoice}
                    onError={(error) => void errors.push(error)}
                />,
            ),
        )
        await run(container)
    })
    expect(errors).toEqual([])
}

clientTest('names its sections and their tables', async () => {
    await withInvoiceView(await creditNote(), async (view) => {
        const headings = byTag(view, 'H3')
        expect(headings.map(({ textContent }) => textContent)).toEqual([
            'Document',
            'Parties',
            'Delivery',
            'References',
            'Line items (2)',
            'Allowances and charges',
            'VAT breakdown',
            'Totals',
            'Payment',
            'Notes',
        ])
        expect(byTag(view, 'H4').map(({ textContent }) => textContent)).toEqual(
            [
                'Seller',
                'Buyer',
                'Payee',
                "Seller's tax representative",
                'Payment means 1',
                'Payment means 2',
                'Payment means 3',
            ],
        )
        const ids = new Map(
            headings.map((heading) => [
                heading.getAttribute('id'),
                heading.textContent,
            ]),
        )
        expect(ids.size).toBe(headings.length)
        const tables = byTag(view, 'TABLE')
        expect(
            tables.map((table) =>
                ids.get(table.getAttribute('aria-labelledby')),
            ),
        ).toEqual([
            'Line items (2)',
            'Allowances and charges',
            'VAT breakdown',
            'Totals',
        ])
        const headers = tables.map((table) =>
            byTag(table, 'TH').map(
                (cell) => `${cell.getAttribute('scope')} ${cell.textContent}`,
            ),
        )
        expect(headers[0]).toEqual([
            'col No.',
            'col Item',
            'col Quantity',
            'col Unit price',
            'col VAT',
            'col Net amount',
        ])
        expect(headers[3]?.at(-1)).toBe('row Amount due')
        expect(cells(tables[2]!)).toEqual([
            ['Standard rate (S)', '19%', '€190.00', '€36.10'],
            [
                'Exempt (E)Exempt from VAT (VATEX-EU-132)',
                '0%',
                '€50.00',
                '€0.00',
            ],
        ])
    })
})

clientTest('switches between formatted and original values', async () => {
    await withInvoiceView(await creditNote(), async (view) => {
        const [toggle] = byTag(view, 'BUTTON')
        expect(toggle?.textContent).toBe('Show original values')
        expect(toggle?.getAttribute('aria-pressed')).toBe('false')
        function issueDate() {
            return byTag(view, 'DT').find(
                ({ textContent }) => textContent === 'Issue date',
            )!.parentNode!.children[1]!
        }
        expect(issueDate().textContent).toBe('Dec 18, 2026')
        // The tooltip has the text of the XML.
        expect(issueDate().children[0]?.getAttribute('title')).toBe(
            'XML: 20261218',
        )
        await fire(toggle!, 'click')
        expect(toggle?.getAttribute('aria-pressed')).toBe('true')
        expect(issueDate().textContent).toBe('20261218')
        expect(issueDate().children).toEqual([])
        expect(cells(byTag(view, 'TABLE')[0]!)[0]).toEqual([
            '1',
            '▸ Network switch',
            '2 C62',
            '100.00',
            'S 19',
            '195.00',
        ])
        await fire(toggle!, 'click')
        expect(issueDate().textContent).toBe('Dec 18, 2026')
    })
})

clientTest('opens the details of a line item below it', async () => {
    await withInvoiceView(await creditNote(), async (view) => {
        function lines() {
            return byTag(view, 'TABLE')[0]!
        }
        const buttons = byTag(lines(), 'BUTTON')
        // The second line has nothing beyond its columns.
        expect(buttons.map(({ textContent }) => textContent)).toEqual([
            '▸ Network switch',
        ])
        const button = buttons[0]!
        expect(button.getAttribute('aria-expanded')).toBe('false')
        expect(button.getAttribute('aria-controls')).toBeUndefined()
        await fire(button, 'click')
        expect(button.getAttribute('aria-expanded')).toBe('true')
        const rows = byTag(byTag(lines(), 'TBODY')[0]!, 'TR')
        expect(rows).toHaveLength(3)
        const details = rows[1]!
        expect(details.getAttribute('id')).toBe(
            button.getAttribute('aria-controls'),
        )
        expect(details.children[0]?.getAttribute('colSpan')).toBe('6')
        expect(
            byTag(details, 'DT')
                .slice(0, 3)
                .map(({ textContent }) => textContent),
        ).toEqual(['Description', 'Note', "Seller's item ID"])
        expect(rows[2]?.children[1]?.textContent).toBe('Training')
        await fire(button, 'click')
        expect(button.getAttribute('aria-expanded')).toBe('false')
        expect(byTag(byTag(lines(), 'TBODY')[0]!, 'TR')).toHaveLength(2)
    })
})

clientTest('shows an invoice with many line items', async () => {
    const invoice = await invoiceOf(manyLinesInvoice(400))
    await withInvoiceView(invoice, async (view) => {
        expect(byTag(view, 'H3').map(({ textContent }) => textContent)).toEqual(
            ['Document', 'Line items (400)', 'Totals'],
        )
        const table = byTag(view, 'TABLE')[0]!
        const rows = cells(table)
        expect(rows).toHaveLength(400)
        expect(rows[399]).toEqual([
            '400',
            '▸ Item 400',
            '2 units (C62)',
            '€1.50',
            'S 19%',
            '€3.00',
        ])
        const buttons = byTag(table, 'BUTTON')
        expect(buttons).toHaveLength(8)
        await fire(buttons[7]!, 'click')
        expect(cells(table)).toHaveLength(401)
        expect(cells(table)[400]).toEqual(['DescriptionBatch 8'])
    })
})

clientTest('has each label and name from the language', async () => {
    await withInvoiceView(
        await creditNote(),
        async (view) => {
            const details = byTag(view, 'BUTTON').filter(
                (button) => button.getAttribute('aria-expanded') === 'false',
            )
            for (const button of details)
                // eslint-disable-next-line no-await-in-loop -- One line after another.
                await fire(button, 'click')
            const labels = ['H3', 'H4', 'TH', 'DT'].flatMap((tag) =>
                byTag(view, tag),
            )
            expect(labels.length).toBeGreaterThan(80)
            // The subject codes of the notes have no names.
            expect(labels.flatMap(unmarkedTexts)).toEqual(['(AAI)', '(ADU)'])
            function values(label: string) {
                return byTag(view, 'DT')
                    .filter(({ textContent }) => textContent === `⟦${label}⟧`)
                    .map((term) => term.parentNode!.children[1]!.textContent)
            }
            expect(values('Dokumentart')).toEqual(['⟦Gutschrift⟧ (381)'])
            expect(values('Rechnungsdatum')).toEqual(['18.12.2026'])
            expect(values('Abrechnungszeitraum')[0]).toBe(
                '01.11.2026 – 30.11.2026',
            )
            const [lines, , taxes] = byTag(view, 'TABLE')
            expect(cells(lines!)[0]).toEqual([
                '1',
                '▾ Network switch',
                '2 ⟦Einheiten⟧ (C62)',
                '100,00\u00a0€',
                'S 19\u00a0%',
                '195,00\u00a0€',
            ])
            expect(cells(taxes!)[1]).toEqual([
                '⟦Steuerbefreit⟧ (E)Exempt from VAT (VATEX-EU-132)',
                '0\u00a0%',
                '50,00\u00a0€',
                '0,00\u00a0€',
            ])
            // The XML keeps its own form behind the button.
            await fire(byTag(view, 'BUTTON')[0]!, 'click')
            expect(values('Rechnungsdatum')).toEqual(['20261218'])
            expect(cells(lines!)[0]!.slice(2)).toEqual([
                '2 C62',
                '100.00',
                'S 19',
                '195.00',
            ])
        },
        markedGerman,
    )
})
