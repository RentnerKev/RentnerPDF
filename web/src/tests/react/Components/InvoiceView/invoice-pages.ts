// Pages of text and invoice data for the tests of the comparison with the
// pages. The data is the synthetic Factur-X invoice of the ZUGFeRD recipe.
import { readXmlInvoice } from '../../../../invoice/read-xml-invoice.ts'
import type { XmlInvoice } from '../../../../invoice/Types/xml-invoice.types.ts'
import { invoicePageText } from '../../../../react/Components/InvoiceView/invoice-page-text.ts'
import type { InvoicePageText } from '../../../../react/Components/InvoiceView/Types/invoice-comparison.types.ts'
import type { PdfTextRun } from '../../../../viewer/core.ts'
import { fixture } from '../../../fixtures.ts'

/** A line of a page: one run, or cells far apart. */
export type PageLine = string | readonly string[]

const charWidth = 5
const height = 10
const lineHeight = 14
const cellGap = 40

/** The runs of lines of text, each cell one run, as a page content has them. */
export function runsOf(lines: readonly PageLine[]): PdfTextRun[] {
    return lines.flatMap((line, index) => {
        let x = 50
        return (typeof line === 'string' ? [line] : line).map((text) => {
            const run = {
                x,
                y: 50 + index * lineHeight,
                width: text.length * charWidth,
                height,
                text,
            }
            x += run.width + cellGap
            return run
        })
    })
}

/** The text of a page with these lines. */
export function pageOf(
    page: number,
    lines: readonly PageLine[],
): InvoicePageText {
    return invoicePageText(page, runsOf(lines))
}

export function facturXml(): string {
    return new TextDecoder().decode(fixture('zugferd/factur-x.xml'))
}

export async function invoiceOf(xml: string): Promise<XmlInvoice> {
    const reading = await readXmlInvoice(xml)
    if (reading.status !== 'ready') throw new Error(JSON.stringify(reading))
    return reading.invoice
}

/** The Factur-X invoice with a VAT identifier for the buyer as well. */
export function withBuyerVatId(xml: string): string {
    return xml.replace(
        '<ram:CountryID>DE</ram:CountryID>\n                </ram:PostalTradeAddress>\n            </ram:BuyerTradeParty>',
        '<ram:CountryID>DE</ram:CountryID>\n                </ram:PostalTradeAddress>\n                <ram:SpecifiedTaxRegistration>\n                    <ram:ID schemeID="VA">DE987654321</ram:ID>\n                </ram:SpecifiedTaxRegistration>\n            </ram:BuyerTradeParty>',
    )
}

/** A German page of the Factur-X invoice, as the ZUGFeRD recipe writes it. */
export const germanPage: readonly PageLine[] = [
    'Muster IT GmbH · Musterstraße 1 · 12345 Musterstadt',
    'Beispiel AG',
    'Beispielweg 2',
    '54321 Beispielstadt',
    'Rechnung RE-2026-0042',
    ['Rechnungsdatum:', '01.12.2026'],
    ['Leistungsdatum:', '30.11.2026'],
    ['Pos.', 'Beschreibung', 'Menge', 'Einzelpreis', 'Gesamt'],
    ['1', 'IT-Wartungsvertrag Dezember 2026', '1', '450,00 €', '450,00 €'],
    ['2', 'Einrichtung Firewall, Stunden', '3', '85,00 €', '255,00 €'],
    ['Nettobetrag', '705,00 €'],
    ['zzgl. 19 % USt.', '133,95 €'],
    ['Rechnungsbetrag', '838,95 €'],
    'Zahlbar bis 15.12.2026 ohne Abzug.',
    'IBAN: DE02 1203 0000 0000 2020 51',
    'USt-IdNr.: DE123456789',
]
