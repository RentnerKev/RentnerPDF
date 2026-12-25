import type { XmlInvoiceJsonReader } from './Types/xml-invoice-reader.types.ts'
import type {
    XmlInvoiceReading,
    XmlInvoiceReadOptions,
} from './Types/xml-invoice.types.ts'
import { readWithin } from './wasm-invoice-reader.ts'
import { runXmlInvoice, wasmUrlOf } from './xml-invoice-engine.ts'
import { xmlInvoiceReader } from './xml-invoice-reader.ts'

/**
 * @experimental Reads the business data of an electronic invoice from its
 * XML: the CII of Factur-X and ZUGFeRD 2.x from MINIMUM to EXTENDED and of
 * XRechnung, and UBL 2.1 invoices and credit notes. Bytes are decoded by
 * their byte order mark or encoding declaration, in UTF-8 without either.
 * UTF-16 and the single-byte encodings of the WHATWG Encoding Standard are
 * read too; the multi-byte encodings of Chinese, Japanese and Korean are
 * unreadable, with reason `encoding`.
 *
 * The reader is the Rust engine's: the native addon in Node.js and Bun, or
 * a WebAssembly module of its own in browsers, Deno and Cloudflare Workers,
 * which loads on first use. It refuses document type declarations and XML
 * beyond `options.limits`. It does not validate the invoice: every value
 * keeps its original text and its position in the XML for that, and
 * `validateXmlInvoice()` checks the rules.
 */
export async function readXmlInvoice(
    xml: string | Uint8Array,
    options: XmlInvoiceReadOptions = {},
): Promise<XmlInvoiceReading> {
    return readXmlInvoiceFrom(wasmUrlOf(options), xml, options)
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
    return (await runXmlInvoice(
        load,
        xml,
        options,
        signal,
    )) as XmlInvoiceReading
}
