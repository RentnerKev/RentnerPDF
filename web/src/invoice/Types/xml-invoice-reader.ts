/**
 * A function of the Rust reader of invoice XML: the JSON of what it makes
 * of bytes, or of a string when `text` is true.
 */
export type XmlInvoiceReader = (
    xml: Uint8Array | string,
    text: boolean,
    maxInputBytes: number,
    maxDepth: number,
    maxElements: number,
    maxAttributes: number,
) => string

/**
 * The Rust reader of invoice XML: `read` makes the JSON of an
 * `XmlInvoiceReading` for `readXmlInvoice()`, `validate` that of an
 * `XmlInvoiceValidation` for `validateXmlInvoice()`.
 */
export interface XmlInvoiceEngine {
    readonly read: XmlInvoiceReader
    readonly validate: XmlInvoiceReader
}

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
    /** Validates the input into the output; 0 on success. */
    readonly rpdf_invoice_validate: (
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
