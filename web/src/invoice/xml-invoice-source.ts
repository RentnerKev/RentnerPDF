// The XML that readXmlInvoice() and the other functions for received
// invoices take.
import type { XmlInvoiceSource } from './Types/xml-invoice.types.ts'

/** The XML as the reader takes it. */
export function xmlInvoiceInput(xml: XmlInvoiceSource): string | Uint8Array {
    if (typeof xml === 'string' || xml instanceof Uint8Array) return xml
    if (xml instanceof ArrayBuffer) return new Uint8Array(xml)
    throw new TypeError(
        'The invoice XML must be a string, a Uint8Array or an ArrayBuffer',
    )
}

/** The bytes of the XML, of a string in UTF-8. */
export function xmlInvoiceBytes(xml: XmlInvoiceSource): Uint8Array {
    const input = xmlInvoiceInput(xml)
    return typeof input === 'string' ? new TextEncoder().encode(input) : input
}
