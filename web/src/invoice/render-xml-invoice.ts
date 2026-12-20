import { throwIfAborted } from '../engine/abort.ts'
import { RentnerPdfError } from '../engine/errors.ts'
import { getDefaultEngine } from '../engine/render.ts'
import type { PdfBytes } from '../engine/Types/render-result.ts'
import { readXmlInvoice } from './read-xml-invoice.ts'
import { sha256Hex } from './sha256.ts'
import type { XmlInvoiceRenderOptions } from './Types/render-xml-invoice.ts'
import type { XmlInvoiceReading } from './Types/xml-invoice.ts'
import { xmlInvoiceDocument } from './xml-invoice-document.ts'

type Refused = Exclude<XmlInvoiceReading, { readonly status: 'ready' }>

/** The error of XML that the reader does not take, with its reading as details. */
function refusedError(fileName: string, reading: Refused): RentnerPdfError {
    if (reading.status === 'unsupported') {
        return new RentnerPdfError(
            'INVOICE_INVALID',
            `${fileName} is no CII or UBL 2.1 invoice or credit note that readXmlInvoice() reads, such as ZUGFeRD 1.0 or Order-X`,
            undefined,
            { details: { status: 'unsupported' } },
        )
    }
    const { status, reason, message, line, column, encoding } = reading
    const position =
        line === undefined
            ? ''
            : ` at line ${line}${column === undefined ? '' : `, column ${column}`}`
    return new RentnerPdfError(
        'INVOICE_INVALID',
        `${fileName} is unreadable (${reason}${position}): ${message}`,
        undefined,
        {
            details: {
                status,
                reason,
                message,
                ...(line === undefined ? {} : { line: String(line) }),
                ...(column === undefined ? {} : { column: String(column) }),
                ...(encoding === undefined ? {} : { encoding }),
            },
        },
    )
}

/**
 * @experimental Renders an electronic invoice from its XML as a PDF for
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
    xml: string | Uint8Array,
    options: XmlInvoiceRenderOptions,
): Promise<PdfBytes> {
    const { fileName, locale = 'en', engine, signal } = options
    if (typeof fileName !== 'string' || fileName.trim() === '') {
        throw new TypeError('options.fileName must name the XML file')
    }
    if (locale !== 'en' && locale !== 'de') {
        throw new TypeError("options.locale must be 'en' or 'de'")
    }
    throwIfAborted(signal)
    const bytes = typeof xml === 'string' ? new TextEncoder().encode(xml) : xml
    const [reading, sha256] = await Promise.all([
        readXmlInvoice(xml, options),
        sha256Hex(bytes),
    ])
    throwIfAborted(signal)
    if (reading.status !== 'ready') throw refusedError(fileName, reading)
    const document = xmlInvoiceDocument(
        reading.invoice,
        { fileName, sha256 },
        locale,
    )
    return (engine ?? (await getDefaultEngine())).render(document, { signal })
}
