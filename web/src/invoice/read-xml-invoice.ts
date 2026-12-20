import { assetUrl, resolveAssetBaseUrl } from '../engine/asset-base.ts'
import type {
    XmlInvoiceLimits,
    XmlInvoiceReading,
    XmlInvoiceReadOptions,
} from './Types/xml-invoice.ts'
import type {
    XmlInvoiceJsonReader,
    XmlInvoiceReadLimits,
} from './Types/xml-invoice-reader.ts'
import { readWithin } from './wasm-invoice-reader.ts'
import { xmlInvoiceReader } from './xml-invoice-reader.ts'

const defaultLimits: XmlInvoiceReadLimits = {
    maxInputBytes: 32 * 1024 * 1024,
    maxDepth: 64,
    maxElements: 1_000_000,
    maxAttributes: 1_000_000,
}

function limitsOf(limits: XmlInvoiceLimits = {}): XmlInvoiceReadLimits {
    const limit = (name: keyof XmlInvoiceLimits): number => {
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

/**
 * The reader writes every field, an absent value as null; the model has
 * the field with the value undefined.
 */
function withUndefined(node: unknown): void {
    if (typeof node !== 'object' || node === null) return
    if (Array.isArray(node)) {
        for (const item of node) withUndefined(item)
        return
    }
    const fields = node as Record<string, unknown>
    for (const key of Object.keys(fields)) {
        if (fields[key] === null) fields[key] = undefined
        else withUndefined(fields[key])
    }
}

/**
 * @experimental Reads the business data of an electronic invoice from its
 * XML: the CII of Factur-X and ZUGFeRD 2.x from MINIMUM to EXTENDED and of
 * XRechnung, and UBL 2.1 invoices and credit notes. Bytes are decoded by
 * their byte order mark or encoding declaration, in UTF-8 without either.
 *
 * The reader is the Rust engine's: the native addon in Node.js and Bun, or
 * a WebAssembly module of its own in browsers, Deno and Cloudflare Workers,
 * which loads on first use. It refuses document type declarations and XML
 * beyond `options.limits`. It does not validate the invoice: every value
 * keeps its original text and its position in the XML for that.
 */
export async function readXmlInvoice(
    xml: string | Uint8Array,
    options: XmlInvoiceReadOptions = {},
): Promise<XmlInvoiceReading> {
    const base = resolveAssetBaseUrl(options.assetBaseUrl)
    return readXmlInvoiceFrom(
        base === undefined
            ? undefined
            : assetUrl('wasm/pkg/rentnerpdf_invoice.wasm', base),
        xml,
        options,
    )
}

/**
 * `readXmlInvoice()` with the WebAssembly module at `wasm`; the package's
 * own without it. An aborted `signal` rejects once the reader has loaded,
 * before the XML is read.
 */
export async function readXmlInvoiceFrom(
    wasm: URL | undefined,
    xml: string | Uint8Array,
    options: XmlInvoiceReadOptions = {},
    signal?: AbortSignal,
): Promise<XmlInvoiceReading> {
    return readXmlInvoiceWith(
        async () => {
            const read = await xmlInvoiceReader(wasm)
            return (input, limits) => readWithin(read, input, limits)
        },
        xml,
        options,
        signal,
    )
}

/**
 * `readXmlInvoice()` with the reader that `load` gives, such as one in the
 * viewer's worker. An aborted `signal` rejects once the reader has loaded,
 * before the XML is read.
 */
export async function readXmlInvoiceWith(
    load: () => Promise<XmlInvoiceJsonReader>,
    xml: string | Uint8Array,
    options: XmlInvoiceReadOptions = {},
    signal?: AbortSignal,
): Promise<XmlInvoiceReading> {
    const limits = limitsOf(options.limits)
    // Refuse what is too large before copying it to the reader.
    const size = typeof xml === 'string' ? xml.length : xml.byteLength
    if (size > limits.maxInputBytes)
        return {
            status: 'unreadable',
            reason: 'limit',
            message: `The XML is larger than ${limits.maxInputBytes} bytes`,
        }
    const read = await load()
    // Loading can take a while: skip the XML of a request given up meanwhile.
    signal?.throwIfAborted()
    const reading: unknown = JSON.parse(await read(xml, limits))
    withUndefined(reading)
    return reading as XmlInvoiceReading
}
