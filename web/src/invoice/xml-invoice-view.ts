// The document of renderXmlInvoice() without an engine, so that the viewer
// builds the same view on the page and writes it in its worker.
import { throwIfAborted } from '../engine/abort.ts'
import { RentnerPdfError } from '../engine/errors.ts'
import type { PdfElement } from '../jsx/Types/element.types.ts'
import { sha256Hex } from './sha256.ts'
import type { XmlInvoiceRenderOptions } from './Types/render-xml-invoice.types.ts'
import type {
    XmlInvoiceReading,
    XmlInvoiceSource,
} from './Types/xml-invoice.types.ts'
import { xmlInvoiceDocument } from './xml-invoice-document.ts'
import { xmlInvoiceBytes } from './xml-invoice-source.ts'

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
 * The view of invoice XML that `renderXmlInvoice()` renders: checks the
 * options, hashes the bytes (a string as UTF-8) while `read` reads them,
 * and rejects XML that the reader refuses with `INVOICE_INVALID`.
 */
export async function xmlInvoiceView(
    xml: XmlInvoiceSource,
    options: Pick<XmlInvoiceRenderOptions, 'fileName' | 'locale' | 'signal'>,
    read: (xml: XmlInvoiceSource) => Promise<XmlInvoiceReading>,
): Promise<PdfElement> {
    const { fileName, locale = 'en', signal } = options
    if (typeof fileName !== 'string' || fileName.trim() === '') {
        throw new TypeError('options.fileName must name the XML file')
    }
    if (locale !== 'en' && locale !== 'de') {
        throw new TypeError("options.locale must be 'en' or 'de'")
    }
    throwIfAborted(signal)
    const bytes = xmlInvoiceBytes(xml)
    const [reading, sha256] = await Promise.all([read(xml), sha256Hex(bytes)])
    throwIfAborted(signal)
    if (reading.status !== 'ready') throw refusedError(fileName, reading)
    return xmlInvoiceDocument(reading.invoice, { fileName, sha256 }, locale)
}
