import { ciiNamespace, readCii } from './read-cii.ts'
import { readUbl, ublNamespaces } from './read-ubl.ts'
import type {
    XmlInvoiceLimits,
    XmlInvoiceReading,
    XmlInvoiceReadOptions,
    XmlInvoiceSyntax,
} from './Types/xml-invoice.ts'
import type { XmlElement, XmlLimits } from './Types/xml-reader.ts'
import { decodeXml, readXml, XmlReadError } from './xml-reader.ts'

const defaultLimits: XmlLimits = {
    maxInputBytes: 32 * 1024 * 1024,
    maxDepth: 64,
    maxElements: 1_000_000,
    maxAttributes: 1_000_000,
}

function limitsOf(limits: XmlInvoiceLimits = {}): XmlLimits {
    const limit = (name: keyof XmlLimits): number => {
        const value = limits[name] ?? defaultLimits[name]
        if (typeof value !== 'number' || !(value >= 0))
            throw new TypeError(`limits.${name} must be a number of at least 0`)
        return value
    }
    return {
        maxInputBytes: limit('maxInputBytes'),
        maxDepth: limit('maxDepth'),
        maxElements: limit('maxElements'),
        maxAttributes: limit('maxAttributes'),
    }
}

function syntaxOf({
    localName,
    namespace,
}: XmlElement): XmlInvoiceSyntax | undefined {
    if (localName === 'CrossIndustryInvoice' && namespace === ciiNamespace)
        return 'cii'
    if (localName === 'Invoice' && namespace === ublNamespaces.invoice)
        return 'ubl-invoice'
    if (localName === 'CreditNote' && namespace === ublNamespaces.creditNote)
        return 'ubl-credit-note'
    return undefined
}

function rootOf(xml: string | Uint8Array, limits: XmlLimits): XmlElement {
    const size = typeof xml === 'string' ? xml.length : xml.byteLength
    if (size > limits.maxInputBytes)
        throw new XmlReadError(
            'limit',
            `The XML is larger than ${limits.maxInputBytes} bytes`,
        )
    const source =
        typeof xml === 'string' ? xml.replace(/^\uFEFF/, '') : decodeXml(xml)
    return readXml(source, limits)
}

/**
 * @experimental Reads the business data of an electronic invoice from its
 * XML: the CII of Factur-X and ZUGFeRD 2.x from MINIMUM to EXTENDED and of
 * XRechnung, and UBL 2.1 invoices and credit notes. Bytes are decoded by
 * their byte order mark or encoding declaration, in UTF-8 without either.
 *
 * The reader needs no browser API and runs in browsers, Node.js, Bun and
 * Cloudflare Workers. It refuses document type declarations and XML beyond
 * `options.limits`. It does not validate the invoice: every value keeps its
 * original text and its position in the XML for that.
 */
export function readXmlInvoice(
    xml: string | Uint8Array,
    options: XmlInvoiceReadOptions = {},
): XmlInvoiceReading {
    const limits = limitsOf(options.limits)
    let root: XmlElement
    try {
        root = rootOf(xml, limits)
    } catch (error) {
        if (!(error instanceof XmlReadError)) throw error
        const { reason, message, line, column } = error
        return line === undefined || column === undefined
            ? { status: 'unreadable', reason, message }
            : { status: 'unreadable', reason, message, line, column }
    }
    const syntax = syntaxOf(root)
    if (syntax === undefined) return { status: 'unsupported' }
    return {
        status: 'ready',
        invoice: syntax === 'cii' ? readCii(root) : readUbl(root, syntax),
    }
}
