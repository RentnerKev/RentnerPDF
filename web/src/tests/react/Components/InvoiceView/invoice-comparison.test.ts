import { describe, expect, test } from 'bun:test'
import { compareInvoice } from '../../../../react/Components/InvoiceView/invoice-comparison.ts'
import { comparedValues } from '../../../../react/Components/InvoiceView/invoice-compared-values.ts'
import { invoicePageText } from '../../../../react/Components/InvoiceView/invoice-page-text.ts'
import type {
    InvoiceComparedField,
    InvoiceComparison,
    InvoicePageText,
} from '../../../../react/Components/InvoiceView/Types/invoice-comparison.types.ts'
import { viewerGerman } from '../../../../react/Components/PdfViewer/viewer-german.ts'
import { viewerText } from '../../../../react/Components/PdfViewer/viewer-text.ts'
import {
    facturXml,
    germanPage,
    invoiceOf,
    pageOf,
    withBuyerVatId,
    type PageLine,
} from './invoice-pages.ts'

const english = viewerText()

async function compare(
    pages: readonly InvoicePageText[],
    xml = facturXml(),
): Promise<InvoiceComparison> {
    return compareInvoice(await invoiceOf(xml), pages)
}

/** The status of each value by its key, and its detail where it has one. */
function statuses({ fields }: InvoiceComparison) {
    return Object.fromEntries(
        fields.map(({ key, status, detail }) => [
            key,
            detail ? `${status}: ${detail(english)}` : status,
        ]),
    )
}

function field({ fields }: InvoiceComparison, key: string) {
    return fields.find((each) => each.key === key)!
}

/** The German page with some of its lines replaced. */
function changed(changes: Readonly<Record<number, PageLine>>) {
    return germanPage.map((line, index) => changes[index] ?? line)
}

/** The German page with the dates of its payment terms replaced. */
function payableBy(dates: string) {
    return pageOf(0, changed({ 13: `Zahlbar bis ${dates}` }))
}

/** The status of an amount due on the German page with one more line. */
async function payableStatus(amount: string, line: string) {
    return statuses(
        await compare(
            [pageOf(0, [...germanPage, line])],
            facturXml().replace(
                '<ram:DuePayableAmount>838.95</ram:DuePayableAmount>',
                `<ram:DuePayableAmount>${amount}</ram:DuePayableAmount>`,
            ),
        ),
    )['totals.payableAmount']
}

/** The page with US dates for the invoice and its due date, and more lines. */
function usPage(...lines: string[]) {
    return pageOf(
        0,
        changed({
            5: ['Invoice date:', '12/12/2026'],
            13: 'Due date: 01/11/2027',
        }).concat(lines),
    )
}

const allMatching = {
    number: 'match',
    issueDate: 'match',
    dueDate: 'match',
    'seller.name': 'match',
    'seller.vatId': 'match',
    'buyer.name': 'match',
    'iban.0': 'match',
    'totals.lineNetAmount': 'match',
    'totals.taxExclusive': 'match',
    'totals.taxTotal': 'match',
    'totals.taxInclusive': 'match',
    'totals.payableAmount': 'match',
    'taxBreakdown.0.rate': 'match',
    'taxBreakdown.0.taxableAmount': 'match',
    'taxBreakdown.0.taxAmount': 'match',
}

describe('the values it compares', () => {
    test('takes the values the pages of an invoice show', async () => {
        const values = comparedValues(await invoiceOf(facturXml()))
        expect(
            values.map(({ key, label, text }) => [
                key,
                label(english),
                text(english)?.shown,
            ]),
        ).toEqual([
            ['number', 'Invoice number', 'RE-2026-0042'],
            ['issueDate', 'Issue date', 'Dec 1, 2026'],
            ['dueDate', 'Due date', 'Dec 15, 2026'],
            ['seller.name', 'Seller name', 'Muster IT GmbH'],
            ['seller.vatId', 'Seller VAT ID', 'DE123456789'],
            ['buyer.name', 'Buyer name', 'Beispiel AG'],
            ['iban.0', 'IBAN', 'DE02 1203 0000 0000 2020 51'],
            ['totals.lineNetAmount', 'Sum of line net amounts', '€705.00'],
            ['totals.taxExclusive', 'Total without VAT', '€705.00'],
            ['totals.taxTotal', 'VAT', '€133.95'],
            ['totals.taxInclusive', 'Total with VAT', '€838.95'],
            ['totals.payableAmount', 'Amount due', '€838.95'],
            ['taxBreakdown.0.rate', 'VAT rate', '19%'],
            [
                'taxBreakdown.0.taxableAmount',
                'Taxable amount at 19%',
                '€705.00',
            ],
            ['taxBreakdown.0.taxAmount', 'VAT at 19%', '€133.95'],
        ])
    })

    test('leaves out a rate of zero, which pages name instead', async () => {
        const xml = facturXml()
            .replaceAll(
                '<ram:CategoryCode>S</ram:CategoryCode>\n                    <ram:RateApplicablePercent>19</ram:RateApplicablePercent>',
                '<ram:CategoryCode>E</ram:CategoryCode>\n                    <ram:RateApplicablePercent>0</ram:RateApplicablePercent>',
            )
            .replace(
                '<ram:CategoryCode>S</ram:CategoryCode>\n                <ram:RateApplicablePercent>19</ram:RateApplicablePercent>',
                '<ram:CategoryCode>E</ram:CategoryCode>\n                <ram:RateApplicablePercent>0</ram:RateApplicablePercent>',
            )
        const keys = comparedValues(await invoiceOf(xml)).map(({ key }) => key)
        expect(keys).not.toContain('taxBreakdown.0.rate')
        expect(keys).toContain('taxBreakdown.0.taxAmount')
    })
})

describe('matching values', () => {
    test('finds every value of a German page', async () => {
        const comparison = await compare([pageOf(0, germanPage)])
        expect(statuses(comparison)).toEqual(allMatching)
    })

    test('marks each place once and jumps to it', async () => {
        const page = pageOf(0, germanPage)
        const comparison = await compare([page])
        const payable = field(comparison, 'totals.payableAmount')
        const inclusive = field(comparison, 'totals.taxInclusive')
        expect(payable.jumps).toEqual(inclusive.jumps)
        expect(payable.jumps).toEqual([
            { page: 0, top: 50 + 12 * 14, left: expect.any(Number) },
        ])
        const texts = comparison.marks.map(({ annotation }) =>
            annotation.type === 'highlight' ? annotation.text : '',
        )
        expect(new Set(texts).size).toBe(texts.length)
        expect(texts).toContain('838,95')
        expect(texts).toContain('RE-2026-0042')
        expect(comparison.marks.map(({ id }) => id)).toEqual(
            texts.map((_, index) => -1 - index),
        )
    })

    test('finds values on a later page and marks them there', async () => {
        const comparison = await compare([
            pageOf(0, germanPage.slice(0, 7)),
            pageOf(1, germanPage.slice(7)),
        ])
        expect(statuses(comparison)).toEqual(allMatching)
        expect(field(comparison, 'totals.payableAmount').jumps[0]!.page).toBe(1)
        expect(field(comparison, 'number').jumps[0]!.page).toBe(0)
        expect(
            comparison.marks.some(
                ({ annotation }) => annotation.pageIndex === 1,
            ),
        ).toBe(true)
    })

    test('finds the due date after the date of a discount in its cell', async () => {
        const xml = facturXml().replace(
            '<udt:DateTimeString format="102">20261215</udt:DateTimeString>',
            '<udt:DateTimeString format="102">20261231</udt:DateTimeString>',
        )
        const skonto = await compare(
            [payableBy('08.12.2026 mit 2 % Skonto, bis 31.12.2026 ohne Abzug')],
            xml,
        )
        expect(statuses(skonto)).toEqual(allMatching)
        expect(field(skonto, 'dueDate').jumps).toHaveLength(1)
        // Without it, every date that the label names differs.
        const other = await compare(
            [payableBy('08.12.2026 mit 2 % Skonto, bis 30.12.2026 ohne Abzug')],
            xml,
        )
        expect(statuses(other).dueDate).toBe(
            'different: The page shows “08.12.2026” and “30.12.2026”.',
        )
    })

    test('takes no due date from the next cell', async () => {
        // The due date of the invoice is the date of delivery here.
        const comparison = await compare([
            pageOf(
                0,
                changed({
                    13: [
                        'Fälligkeitsdatum: 31.12.2026',
                        'Lieferdatum: 15.12.2026',
                    ],
                }),
            ),
        ])
        expect(statuses(comparison).dueDate).toBe(
            'different: The page shows “31.12.2026”.',
        )
    })

    test('reads amounts grouped with spaces and apostrophes as well', async () => {
        expect(await payableStatus('1234.56', 'Zahlbetrag 1 234,56 EUR')).toBe(
            'match',
        )
        expect(await payableStatus('1234.56', "Total CHF 1'234.56")).toBe(
            'match',
        )
        // The cells `1` and `234,56`.
        expect(await payableStatus('234.56', 'Zahlbetrag 1 234,56 EUR')).toBe(
            'match',
        )
        // A difference names the amount at the end.
        expect(await payableStatus('999.99', 'Zahlbetrag 1 234,56 EUR')).toBe(
            'different: The page shows “234,56”.',
        )
        expect(await payableStatus('1234.56', 'Zahlbetrag 12 34,56 EUR')).toBe(
            'different: The page shows “34,56”.',
        )
    })

    test('reads the amount of a cell after a number in the cell before', async () => {
        // `19` and `133,95` are cells that the text joins with a space.
        const comparison = await compare([
            pageOf(0, changed({ 11: 'MwSt 19 133,95 €' })),
        ])
        expect(statuses(comparison)['totals.taxTotal']).toBe('match')
        expect(statuses(comparison)['taxBreakdown.0.taxAmount']).toBe('match')
    })

    test('keeps the VAT IDs of the seller and the buyer apart', async () => {
        const xml = withBuyerVatId(facturXml())
        const page = [...germanPage, 'USt-IdNr.: DE987654321']
        expect(
            statuses(await compare([pageOf(0, page)], xml))['buyer.vatId'],
        ).toBe('match')
        const comparison = await compare(
            [pageOf(0, [...germanPage, 'USt-IdNr.: DE987654322'])],
            xml,
        )
        expect(statuses(comparison)['seller.vatId']).toBe('match')
        expect(statuses(comparison)['buyer.vatId']).toBe(
            'different: The page shows “DE987654322”.',
        )
    })
})

describe('changed values', () => {
    test('reports values the pages show otherwise', async () => {
        const comparison = await compare([
            pageOf(
                0,
                changed({
                    4: 'Rechnung RE-2026-0043',
                    5: ['Rechnungsdatum:', '02.12.2026'],
                    12: ['Rechnungsbetrag', '839,95 €'],
                    14: 'IBAN: DE02 1203 0000 0000 2020 52',
                }),
            ),
        ])
        expect(statuses(comparison)).toEqual({
            ...allMatching,
            number: 'different: The page shows “RE-2026-0043”.',
            issueDate: 'different: The page shows “02.12.2026”.',
            'iban.0':
                'different: The page shows “DE02 1203 0000 0000 2020 52”.',
            'totals.taxInclusive': 'different: The page shows “839,95”.',
            'totals.payableAmount': 'different: The page shows “839,95”.',
        })
        // Different values come first, with a jump to them.
        expect(comparison.fields[0]!.status).toBe('different')
        expect(field(comparison, 'number').jumps).toHaveLength(1)
    })

    test('reports a changed VAT amount and rate', async () => {
        const comparison = await compare([
            pageOf(0, changed({ 11: ['zzgl. 7 % USt.', '133,95 €'] })),
        ])
        expect(statuses(comparison)['taxBreakdown.0.rate']).toBe(
            'different: The page shows “7 %”.',
        )
        expect(statuses(comparison)['taxBreakdown.0.taxAmount']).toBe('match')
    })

    test('is not sure when one label shows the value and another one', async () => {
        const comparison = await compare([
            pageOf(0, [...germanPage, ['Rechnungsdatum:', '03.12.2026']]),
        ])
        expect(statuses(comparison).issueDate).toBe(
            'unclear: The pages show it and “03.12.2026” under the same label.',
        )
    })

    test('does not take another value under a shared label as a difference', async () => {
        // `Gesamt` names the total with VAT and the amount due; a line
        // total in its column is no difference.
        const comparison = await compare([
            pageOf(0, [...germanPage, ['Gesamt', '450,00 €']]),
        ])
        expect(statuses(comparison)).toEqual(allMatching)
    })

    test('reports another value under a shared label when the value is nowhere', async () => {
        const comparison = await compare([
            pageOf(0, changed({ 12: ['Gesamt', '900,00 €'] })),
        ])
        expect(statuses(comparison)['totals.payableAmount']).toBe(
            'different: The page shows “900,00”.',
        )
    })
})

describe('values the pages do not show reliably', () => {
    test('does not count a value inside a longer one', async () => {
        const comparison = await compare([
            pageOf(
                0,
                changed({
                    0: 'Muster IT GmbH & Co. KG · Musterstraße 1',
                    4: 'Bestellung RE-2026-0042-A',
                }),
            ),
        ])
        expect(statuses(comparison)['seller.name']).toBe('missing')
        expect(statuses(comparison).number).toBe('missing')
    })

    test('ignores a common label with other words beside it', async () => {
        const comparison = await compare([
            pageOf(0, [...germanPage, 'Datum der Lieferung 30.11.2026']),
        ])
        expect(statuses(comparison).issueDate).toBe('match')
    })

    test('reports an ambiguous slash date as not comparable', async () => {
        const comparison = await compare([
            pageOf(0, changed({ 5: ['Invoice date:', '01/12/2026'] })),
        ])
        expect(statuses(comparison).issueDate).toBe(
            'unclear: The pages show “01/12/2026”, which can be read in more than one way.',
        )
        const decided = await compare([
            pageOf(
                0,
                changed({
                    5: ['Invoice date:', '01/12/2026'],
                    13: 'Due date: 15/12/2026',
                }),
            ),
        ])
        expect(statuses(decided).issueDate).toBe('match')
        expect(statuses(decided).dueDate).toBe('match')
    })

    test('does not let a slash date whose day is its month decide the order', async () => {
        const xml = facturXml()
            .replace('>20261201<', '>20261212<')
            .replace('>20261215<', '>20270111<')
        const open = await compare([usPage()], xml)
        expect(statuses(open).issueDate).toBe('match')
        expect(statuses(open).dueDate).toBe(
            'unclear: The pages show “01/11/2027”, which can be read in more than one way.',
        )
        const decided = await compare([usPage('Delivered 12/25/2026')], xml)
        expect(statuses(decided).dueDate).toBe('match')
    })

    test('does not look for a short value without its label', async () => {
        const xml = facturXml().replace(
            '<ram:ID>RE-2026-0042</ram:ID>',
            '<ram:ID>42</ram:ID>',
        )
        const comparison = await compare(
            [pageOf(0, changed({ 4: 'Auftrag 42' }))],
            xml,
        )
        expect(statuses(comparison).number).toBe(
            'unclear: It is too short to look for without a label beside it.',
        )
        const labelled = await compare(
            [pageOf(0, changed({ 4: 'Rechnungsnummer: 42' }))],
            xml,
        )
        expect(statuses(labelled).number).toBe('match')
    })

    test('reports a value the pages leave out as not found', async () => {
        const comparison = await compare([
            pageOf(
                0,
                germanPage.filter((_, index) => index !== 14),
            ),
        ])
        expect(statuses(comparison)['iban.0']).toBe('missing')
    })

    test('cannot compare the pages of a scan', async () => {
        const comparison = await compare([
            invoicePageText(0, []),
            invoicePageText(1, []),
        ])
        expect(new Set(comparison.fields.map(({ status }) => status))).toEqual(
            new Set(['unclear']),
        )
        expect(comparison.fields[0]!.detail?.(english)).toBe(
            'The pages have no text to compare, as in a scan.',
        )
        expect(comparison.marks).toEqual([])
    })

    test('does not report a value as not found beside a page without text', async () => {
        const comparison = await compare([
            pageOf(0, germanPage.slice(0, 7)),
            invoicePageText(1, []),
        ])
        expect(statuses(comparison).number).toBe('match')
        expect(statuses(comparison)['iban.0']).toBe(
            'unclear: It is not found. Page 2 has no text to compare.',
        )
    })

    test('cannot compare a value the invoice data has in no valid form', async () => {
        const xml = facturXml().replace(
            '<ram:DuePayableAmount>838.95</ram:DuePayableAmount>',
            '<ram:DuePayableAmount>838,95</ram:DuePayableAmount>',
        )
        const comparison = await compare([pageOf(0, germanPage)], xml)
        const payable: InvoiceComparedField = field(
            comparison,
            'totals.payableAmount',
        )
        expect(payable.status).toBe('unclear')
        expect(payable.detail?.(english)).toBe(
            'The invoice data has no decimal number here.',
        )
    })
})

test('names its result in the language of the viewer', async () => {
    const german = viewerText(viewerGerman)
    const comparison = await compare([
        payableBy('22.12.2026'),
        invoicePageText(1, []),
        invoicePageText(2, []),
    ])
    const { label, text, detail, status } = field(comparison, 'dueDate')
    expect(status).toBe('different')
    expect(label(german)).toBe('Fällig am')
    expect(text(german)?.shown).toBe('15.12.2026')
    expect(detail?.(german)).toBe('Die Seite zeigt „22.12.2026“.')
    // The same result in English.
    expect(label(english)).toBe('Due date')
    expect(text(english)?.shown).toBe('Dec 15, 2026')
    const labels = comparison.fields.map((each) => each.label(german))
    expect(labels).toContain('Name des Verkäufers')
    expect(labels).toContain('Steuerbasis bei 19\u00a0%')
    const missing = await compare([
        pageOf(0, germanPage.slice(0, 7)),
        invoicePageText(1, []),
        invoicePageText(2, []),
    ])
    expect(field(missing, 'iban.0').detail?.(german)).toBe(
        'Der Wert ist nicht zu finden. Die Seiten 2 und 3 haben keinen Text zum Vergleichen.',
    )
})
