/**
 * The XML of an electronic invoice inside a PDF, as `getInvoiceFile` reads
 * it from a Factur-X or ZUGFeRD file.
 */
export interface InvoiceFile {
    /**
     * Its name in the PDF, for example `factur-x.xml`. Whoever made the PDF
     * chose it, so do not use it as a path.
     */
    readonly name: string
    /**
     * Its bytes as the PDF has them, not checked. Empty if the PDF is
     * damaged there and they cannot be decoded; a damage that can be decoded
     * changes them.
     */
    readonly xml: Uint8Array<ArrayBuffer>
}

/** Options of `getInvoiceFile` and `Engine.getInvoiceFile`. */
export interface GetInvoiceFileOptions {
    /** Cancels the search, like the signal of `exportPages`. */
    readonly signal?: AbortSignal
}
