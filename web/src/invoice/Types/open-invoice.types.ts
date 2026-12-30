import type { PdfBytes } from '../../engine/Types/render-result.types.ts'
import type { ReceivedInvoice } from './received-invoice.types.ts'
import type { XmlInvoiceRenderOptions } from './render-xml-invoice.types.ts'
import type { XmlInvoiceReport } from './xml-invoice-report.types.ts'
import type { XmlInvoice, XmlInvoiceReadOptions } from './xml-invoice.types.ts'
import type {
    XmlInvoiceFinding,
    XmlInvoiceUnchecked,
} from './xml-invoice-validation.types.ts'

/**
 * A PDF or the XML of an invoice: the `File` of an upload, a `Blob`, or the
 * bytes. A string is the XML itself, not a path.
 */
export type InvoiceSource = Blob | Uint8Array | ArrayBuffer | string

/** Options of `openInvoice()`. */
export interface OpenInvoiceOptions extends XmlInvoiceReadOptions {
    /**
     * The name of an XML file, which the report and the PDF of the invoice
     * show. A `File` brings its own, and the XML in a PDF has one there.
     */
    readonly fileName?: string
    /**
     * Browsers without the Vite plugin: the URL of a directory with a copy of
     * the package's `dist/wasm/pkg/`. Defaults to the `assetBaseUrl` in the
     * options of `configurePdf()`.
     */
    readonly assetBaseUrl?: string | URL
    /** Cancels the call, which rejects with an `ABORTED` error. */
    readonly signal?: AbortSignal
}

/** Options of `toPdf()` of an opened invoice. */
export type ReceivedInvoicePdfOptions = Pick<
    XmlInvoiceRenderOptions,
    'locale' | 'engine' | 'signal'
>

/** What `validate()` of an opened invoice found. */
export interface ReceivedInvoiceValidation {
    /**
     * Whether the invoice keeps all rules that were checked. Also `false` if
     * its profile has no rules to check, which `message` then says.
     */
    readonly valid: boolean
    /** Each with its `rule`, `message` and position in the XML. */
    readonly errors: readonly XmlInvoiceFinding[]
    /** What does not make the invoice invalid. */
    readonly warnings: readonly XmlInvoiceFinding[]
    /** What was not checked, such as the rules of the EXTENDED profile. */
    readonly unchecked: readonly XmlInvoiceUnchecked[]
    /**
     * Why there was nothing to check: MINIMUM and BASIC WL are no complete
     * invoices. Otherwise `undefined`.
     */
    readonly message: string | undefined
}

/** An invoice that `openInvoice()` could read. */
export interface OpenedInvoice {
    /** The data of the invoice, with the field names of `createInvoice()`. */
    readonly invoice: ReceivedInvoice
    /**
     * Everything that `readXmlInvoice()` finds, each value with its line,
     * column and path in the XML: `xmlInvoice.number?.line`.
     */
    readonly xmlInvoice: XmlInvoice
    /**
     * The XML as it arrived, for example to archive the invoice of a PDF:
     * its bytes, or the string that was opened.
     */
    readonly xml: Uint8Array<ArrayBuffer> | string
    /**
     * The name of the XML, if it has one. The sender chose it, so do not use
     * it as a path.
     */
    readonly fileName: string | undefined
    /** Checks the rules, as `validateXmlInvoice()` does. */
    readonly validate: () => Promise<ReceivedInvoiceValidation>
    /** The result of the validation as JSON, to store or send it. */
    readonly toReport: () => Promise<XmlInvoiceReport>
    /** A PDF for reading and printing, as `renderXmlInvoice()` makes it. */
    readonly toPdf: (options?: ReceivedInvoicePdfOptions) => Promise<PdfBytes>
    readonly code?: undefined
    readonly message?: undefined
}

/**
 * Why there is no invoice:
 *
 * - `NO_INVOICE`: a PDF without an electronic invoice, or a file that is
 *   neither a PDF nor XML.
 * - `UNSUPPORTED`: XML of another kind or version, such as ZUGFeRD 1.0 or
 *   Order-X.
 * - `ENCRYPTED`: a PDF with a password or restricted permissions.
 * - `UNREADABLE`: a damaged PDF, or XML that cannot be read.
 * - `LIMIT_EXCEEDED`: a file beyond the resource limits.
 *
 * A minor release can add a code.
 */
export type InvoiceProblemCode =
    | 'NO_INVOICE'
    | 'UNSUPPORTED'
    | 'ENCRYPTED'
    | 'UNREADABLE'
    | 'LIMIT_EXCEEDED'

/** A file in which `openInvoice()` found no invoice that it can read. */
export interface InvoiceProblem {
    readonly invoice?: undefined
    /** For messages in another language, and to tell the reasons apart. */
    readonly code: InvoiceProblemCode
    /** What is wrong with the file, in English. */
    readonly message: string
}
