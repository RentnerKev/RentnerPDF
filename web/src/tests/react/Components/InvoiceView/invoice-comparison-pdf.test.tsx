// The comparison with the pages on PDFs the engine renders: the samples of
// the Standards workflow, the Factur-X fixture of #320 on a German page,
// pages with changed values, a scan without text and an invoice over two
// pages. The text comes from the viewer's page content, as in the reader.
import { afterAll, describe, expect, test } from 'bun:test'
import {
    createEngine,
    Document,
    Image,
    Page,
    Text,
    View,
} from '../../../../index.ts'
import { readXmlInvoice } from '../../../../invoice/read-xml-invoice.ts'
import { compareInvoice } from '../../../../react/Components/InvoiceView/invoice-comparison.ts'
import { invoicePageText } from '../../../../react/Components/InvoiceView/invoice-page-text.ts'
import type { InvoiceComparison } from '../../../../react/Components/InvoiceView/Types/invoice-comparison.types.ts'
import { viewerText } from '../../../../react/Components/PdfViewer/viewer-text.ts'
import { openPdf } from '../../../../viewer/core.ts'
import { fixture } from '../../../fixtures.ts'
import { eInvoiceSamples } from '../../../standards/e-invoices.tsx'
import { germanPage, type PageLine } from './invoice-pages.ts'

const engine = await createEngine()
afterAll(() => engine.close())

/** Compares the invoice XML of a PDF with its pages, as the invoice tab does. */
async function comparePdf(bytes: Uint8Array): Promise<InvoiceComparison> {
    const pdf = await openPdf(bytes)
    try {
        const file = await pdf.getInvoiceFile()
        if (!file) throw new Error('The PDF has no invoice XML.')
        const reading = await readXmlInvoice(
            new Uint8Array(await file.xml.arrayBuffer()),
        )
        if (reading.status !== 'ready') throw new Error(JSON.stringify(reading))
        const pages = []
        for (let page = 0; page < pdf.pageCount; page++)
            pages.push(
                // eslint-disable-next-line no-await-in-loop -- Pages are read in order, as the tab does.
                invoicePageText(page, (await pdf.getPageContent(page)).text),
            )
        return compareInvoice(reading.invoice, pages)
    } finally {
        pdf.close()
    }
}

function statuses({ fields }: InvoiceComparison) {
    return Object.fromEntries(
        fields.map(({ key, status, detail }) => [
            key,
            detail ? `${status}: ${detail(viewerText())}` : status,
        ]),
    )
}

const factur = {
    standard: 'pdf-a-3b',
    creationDate: '2026-12-01T09:30:00+01:00',
    attachments: [
        {
            name: 'factur-x.xml',
            src: fixture('zugferd/factur-x.xml'),
            mimeType: 'text/xml',
            description: 'Factur-X invoice',
            relationship: 'Alternative',
        },
    ],
    facturX: { conformanceLevel: 'EN 16931' },
} as const

/** Lines of text with cells side by side, as an invoice lays them out. */
function lines(page: readonly PageLine[]) {
    return page.map((line, index) =>
        typeof line === 'string' ? (
            <Text key={index}>{line}</Text>
        ) : (
            <View key={index} className="flex flex-row gap-8">
                {line.map((cell, column) => (
                    <Text key={column}>{cell}</Text>
                ))}
            </View>
        ),
    )
}

/** The Factur-X fixture of #320 in a PDF with these pages. */
function facturPdf(...pages: (readonly PageLine[])[]) {
    return engine.render(
        <Document title="Rechnung RE-2026-0042" lang="de-DE" {...factur}>
            {pages.map((page, index) => (
                <Page key={index} size="A4" className="p-[20mm] text-[10pt]">
                    {lines(page)}
                </Page>
            ))}
        </Document>,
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

describe('the samples of the Standards workflow', () => {
    for (const { name, document } of ['en', 'de'].flatMap((lang) =>
        eInvoiceSamples(lang).flatMap((sample) => [
            {
                name: `${sample.name} in ${lang}`,
                document: sample.document,
            },
            {
                name: `${sample.name} in ${lang} on a complete page`,
                document: sample.complete,
            },
        ]),
    ))
        test(`finds every value of ${name}`, async () => {
            const comparison = await comparePdf(await engine.render(document))
            const unmatched = comparison.fields.filter(
                ({ status }) => status !== 'match',
            )
            // With charges at two VAT rates, no row shows the taxable amounts.
            expect(unmatched.map(({ key }) => key)).toEqual(
                name.startsWith('allowances-and-charges')
                    ? ['taxBreakdown.0.taxableAmount']
                    : [],
            )
            expect(comparison.fields.length).toBeGreaterThan(12)
            for (const field of comparison.fields)
                if (field.status === 'match')
                    expect(field.jumps.length).toBeGreaterThan(0)
        })
})

describe('the Factur-X fixture of #320', () => {
    test('finds every value of a German page', async () => {
        const comparison = await comparePdf(await facturPdf(germanPage))
        expect(statuses(comparison)).toEqual(allMatching)
        for (const { annotation } of comparison.marks) {
            expect(annotation.pageIndex).toBe(0)
            expect(
                annotation.type === 'highlight' && annotation.boxes.length,
            ).toBeGreaterThan(0)
        }
    })

    test('reports the values a page changes', async () => {
        const page = germanPage.map((line, index) =>
            index === 4
                ? 'Rechnung RE-2026-0043'
                : index === 12
                  ? ['Rechnungsbetrag', '893,85 €']
                  : index === 13
                    ? 'Zahlbar bis 22.12.2026 ohne Abzug.'
                    : line,
        )
        const comparison = await comparePdf(await facturPdf(page))
        expect(statuses(comparison)).toEqual({
            ...allMatching,
            number: 'different: The page shows “RE-2026-0043”.',
            dueDate: 'different: The page shows “22.12.2026”.',
            'totals.taxInclusive': 'different: The page shows “893,85”.',
            'totals.payableAmount': 'different: The page shows “893,85”.',
        })
        expect(
            comparison.fields
                .slice(0, 4)
                .map(({ status, jumps }) => [status, jumps.length]),
        ).toEqual(Array.from({ length: 4 }, () => ['different', 1]))
    })

    test('finds the values of an invoice over two pages', async () => {
        const comparison = await comparePdf(
            await facturPdf(germanPage.slice(0, 10), germanPage.slice(10)),
        )
        expect(statuses(comparison)).toEqual(allMatching)
        function pageOf(key: string) {
            return comparison.fields.find((field) => field.key === key)!
                .jumps[0]!.page
        }
        expect(pageOf('number')).toBe(0)
        expect(pageOf('totals.payableAmount')).toBe(1)
        expect(pageOf('iban.0')).toBe(1)
        expect(
            new Set(
                comparison.marks.map(({ annotation }) => annotation.pageIndex),
            ),
        ).toEqual(new Set([0, 1]))
    })

    test('cannot compare a scan without text', async () => {
        const scan = await engine.render(
            <Document title="Rechnung RE-2026-0042" {...factur}>
                <Page size="A4">
                    <Image
                        src={fixture('images/jpeg-dct-gray.jpg')}
                        alt="Scanned invoice"
                        className="w-full"
                    />
                </Page>
            </Document>,
        )
        const comparison = await comparePdf(scan)
        expect(
            comparison.fields.map(
                ({ status, detail }) => `${status}: ${detail?.(viewerText())}`,
            ),
        ).toEqual(
            Object.keys(allMatching).map(
                () =>
                    'unclear: The pages have no text to compare, as in a scan.',
            ),
        )
        expect(comparison.marks).toEqual([])
    })
})
