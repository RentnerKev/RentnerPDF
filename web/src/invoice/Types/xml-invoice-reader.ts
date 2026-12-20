import type { XmlInvoiceLimits } from './xml-invoice.ts'

/**
 * The Rust reader of invoice XML behind `readXmlInvoice()`: the JSON of an
 * `XmlInvoiceReading` for bytes, or for a string when `text` is true.
 */
export type XmlInvoiceReader = (
    xml: Uint8Array | string,
    text: boolean,
    maxInputBytes: number,
    maxDepth: number,
    maxElements: number,
    maxAttributes: number,
) => string

/** The limits of one reading, each of them given. */
export type XmlInvoiceReadLimits = Required<XmlInvoiceLimits>

/**
 * Reads `xml` within `limits` into the JSON of an `XmlInvoiceReading`: at
 * once with a loaded reader, or later in a worker.
 */
export type XmlInvoiceJsonReader = (
    xml: Uint8Array | string,
    limits: XmlInvoiceReadLimits,
) => string | Promise<string>

/** The exports of `rentnerpdf_invoice.wasm`. */
export interface InvoiceWasmExports {
    readonly memory: { readonly buffer: ArrayBuffer }
    readonly rpdf_invoice_abi_version: () => number
    /** The address of `len` bytes for the input; 1 for none, 0 without memory. */
    readonly rpdf_invoice_input: (len: number) => number
    /** Reads the input into the output; 0 on success. */
    readonly rpdf_invoice_read: (
        text: number,
        maxInputBytes: number,
        maxDepth: number,
        maxElements: number,
        maxAttributes: number,
    ) => number
    readonly rpdf_invoice_output_ptr: () => number
    readonly rpdf_invoice_output_len: () => number
    readonly rpdf_invoice_release: () => void
}
