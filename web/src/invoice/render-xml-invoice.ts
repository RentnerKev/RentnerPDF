import { reportWarnings } from '../engine/markup.ts'
import { optionWarnings } from '../engine/option-names.ts'
import { defaultEngine } from '../engine/render.ts'
import type { PdfBytes } from '../engine/Types/render-result.types.ts'
import { readXmlInvoice } from './read-xml-invoice.ts'
import type { XmlInvoiceRenderOptions } from './Types/render-xml-invoice.types.ts'
import type { XmlInvoiceSource } from './Types/xml-invoice.types.ts'
import { xmlInvoiceView } from './xml-invoice-view.ts'

/**
 * Renders an electronic invoice from its XML as a PDF for
 * reading, printing and forwarding: the CII of Factur-X, ZUGFeRD 2.x and
 * XRechnung, and UBL 2.1 invoices and credit notes, as `readXmlInvoice()`
 * reads them. The invoice components show the parties, line items, totals,
 * payment instructions and notes; the other values of the XML follow in
 * generic sections. Labels, numbers and dates follow `options.locale`.
 *
 * The PDF is a view of the XML: its first page states that the XML file is
 * the original invoice and names it with the SHA-256 hash of its bytes
 * (of the UTF-8 encoding for a string), and the footer of every page names
 * it. The PDF embeds no invoice XML and has no Factur-X, ZUGFeRD or
 * XRechnung metadata. The XML is not validated: values are shown as the XML
 * has them where they do not fit their format.
 *
 * XML that the reader refuses rejects with an `INVOICE_INVALID` error whose
 * `details.status` is the reading's status: `unsupported`, or `unreadable`
 * with its `reason`, `message`, `line`, `column` and `encoding`.
 */
export async function renderXmlInvoice(
    xml: XmlInvoiceSource,
    options: XmlInvoiceRenderOptions,
): Promise<PdfBytes> {
    const unknown = optionWarnings('renderXmlInvoice()', options)
    const document = await xmlInvoiceView(xml, options, (input) =>
        readXmlInvoice(input, options),
    )
    const { signal } = options
    const engine = options.engine ?? (await defaultEngine(signal))
    reportWarnings(engine, unknown)
    return engine.render(document, { signal })
}
