import type {
    XmlInvoiceProfile,
    XmlInvoiceSyntax,
} from './xml-invoice.types.ts'
import type {
    XmlInvoiceFinding,
    XmlInvoiceRuleSet,
    XmlInvoiceUnchecked,
    XmlInvoiceValidation,
} from './xml-invoice-validation.types.ts'

/** @experimental Options of `createXmlInvoiceReport()`. */
export interface XmlInvoiceReportOptions {
    /** The name of the checked XML file, such as `RE-2026-0042.xml`. */
    readonly fileName?: string
}

/**
 * @experimental The JSON report of a validation by `validateXmlInvoice()`,
 * with what matches it to its invoice. `createXmlInvoiceReport()` builds
 * it with its keys in this order and `null` for what a result does not
 * have, so `JSON.stringify()` writes the same text for the same input.
 */
export interface XmlInvoiceReport {
    /** Names the format of this object. */
    readonly format: 'rentnerpdf-invoice-validation'
    /**
     * The version of the format. A new field keeps it; a field that is
     * removed or changes its meaning raises it.
     */
    readonly formatVersion: 1
    /** The package that validated the XML and wrote the report. */
    readonly generator: {
        readonly name: 'RentnerPDF'
        readonly version: string
    }
    /** The checked XML, as bytes; a string counts in UTF-8. */
    readonly file: {
        readonly name: string | null
        /** In bytes. */
        readonly size: number
        /** Lowercase hexadecimal digits. */
        readonly sha256: string
    }
    /** The `status` of the validation. */
    readonly status: XmlInvoiceValidation['status']
    /**
     * Why the XML is not validatable or unreadable, as the validation says;
     * otherwise `null`.
     */
    readonly message: string | null
    readonly syntax: XmlInvoiceSyntax | null
    readonly profile: XmlInvoiceProfile | null
    /** The specification identifier (BT-24) as written. */
    readonly specificationId: string | null
    readonly rules: {
        /**
         * The rules that were checked: `EN 16931`, and for XRechnung
         * `XRechnung 3.0.2` besides; empty when none applied.
         */
        readonly checked: readonly XmlInvoiceRuleSet[]
        /**
         * The reference validator with the release of the rules that the
         * validation follows: the XRechnung configuration for XRechnung,
         * otherwise the CEN validation artefacts of EN 16931.
         */
        readonly reference: string
    }
    readonly errors: number
    readonly warnings: number
    /** True if the validation dropped findings after the first 1,000. */
    readonly truncated: boolean
    readonly unchecked: readonly XmlInvoiceUnchecked[]
    /**
     * In the order of the checks, each with the keys `rule`, `severity`,
     * `fields`, `line`, `column`, `path` and `message`.
     */
    readonly findings: readonly XmlInvoiceFinding[]
    /** What the report does not claim. */
    readonly note: string
}
