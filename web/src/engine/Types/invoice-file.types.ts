/**
 * @experimental The XML of an electronic invoice inside a PDF, as
 * `getInvoiceFile` reads it from a Factur-X or ZUGFeRD file.
 */
export interface InvoiceFile {
    /** Its name in the PDF, for example `factur-x.xml`. */
    readonly name: string
    /** The original bytes. Empty if the PDF has them in a damaged form. */
    readonly xml: Uint8Array<ArrayBuffer>
}

/** @experimental Options of `getInvoiceFile` and `Engine.getInvoiceFile`. */
export interface GetInvoiceFileOptions {
    /** Cancels the search, like the signal of `exportPages`. */
    readonly signal?: AbortSignal
}
