// The PDF views of invoice XML (#378) that the Rust visual suite compares
// with its baselines: their IR is committed as
// `fixtures/invoice-views/<name>.json` (`bun run fixtures:generate`), and
// `core/tests/visual.rs` rasterizes them with hayro, an independent PDF
// renderer. `render-xml-invoice.test.ts` keeps the committed IR in sync.
import { invoiceToXml, readXmlInvoice } from '../../index.ts'
import { sha256Hex } from '../../invoice/sha256.ts'
import { xmlInvoiceDocument } from '../../invoice/xml-invoice-document.ts'
import type { PdfElement } from '../../jsx/Types/element.types.ts'
import { fixture } from '../fixtures.ts'
import { manyLinesInvoice } from '../react/Components/InvoiceView/many-lines.ts'
import { eInvoiceSamples } from '../standards/e-invoices.tsx'

export interface XmlInvoiceView {
    readonly name: string
    readonly fileName: string
    readonly xml: Uint8Array
    readonly locale: 'en' | 'de'
}

const sample = eInvoiceSamples().find(
    ({ name }) => name === 'multiple-vat-rates',
)
if (sample === undefined) throw new Error('the Standards samples changed')
const utf8 = new TextEncoder()

/** The views: a credit note in German, an XRechnung UBL and many lines. */
export const xmlInvoiceViews: readonly XmlInvoiceView[] = [
    {
        name: 'invoice-view-credit-note-de',
        fileName: 'all-fields-credit-note.cii.xml',
        xml: fixture('e-invoices/all-fields-credit-note.cii.xml'),
        locale: 'de',
    },
    {
        name: 'invoice-view-xrechnung-ubl-en',
        fileName: `${sample.invoice.number}.xml`,
        xml: utf8.encode(
            invoiceToXml(sample.invoice, { format: 'xrechnung-ubl' }),
        ),
        locale: 'en',
    },
    {
        name: 'invoice-view-many-lines-en',
        fileName: 'many-lines.xml',
        xml: utf8.encode(manyLinesInvoice(120)),
        locale: 'en',
    },
]

/** The document that `renderXmlInvoice()` renders for `view`. */
export async function xmlInvoiceViewDocument(
    view: XmlInvoiceView,
): Promise<PdfElement> {
    const reading = await readXmlInvoice(view.xml)
    if (reading.status !== 'ready') throw new Error(JSON.stringify(reading))
    return xmlInvoiceDocument(
        reading.invoice,
        { fileName: view.fileName, sha256: await sha256Hex(view.xml) },
        view.locale,
    )
}
