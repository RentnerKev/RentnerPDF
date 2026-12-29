import type {
    XmlInvoiceLocation,
    XmlInvoiceProfile,
    XmlInvoiceReading,
    XmlInvoiceSyntax,
} from './xml-invoice.types.ts'

/**
 * The rules that `validateXmlInvoice()` checked: those of
 * EN 16931 with its syntax bindings, and for XRechnung those of XRechnung
 * 3.0.2 besides. The rules and code lists of EN 16931 are those of the CEN
 * validation artefacts 1.3.17, for XRechnung those of 1.3.16, which its
 * official configuration uses.
 *
 * A minor release can follow newer rules and then names another version of
 * XRechnung, so ask for `rules.startsWith('XRechnung')`, not for a version.
 */
export type XmlInvoiceRuleSet = 'EN 16931' | `XRechnung ${string}`

/**
 * A rule that the XML breaks, at the element that breaks it
 * or at the group that lacks it.
 */
export interface XmlInvoiceFinding extends XmlInvoiceLocation {
    /**
     * The identifier of the rule in its specification, such as `BR-CO-10`
     * of EN 16931, `CII-SR-001` of a syntax binding or `BR-DE-15` of
     * XRechnung. Findings of the schema structure start with `XSD-`.
     */
    readonly rule: string
    /** An error makes the invoice invalid; a warning does not. */
    readonly severity: 'error' | 'warning'
    /**
     * The business terms and groups of EN 16931 that the rule concerns,
     * such as `BT-106`; empty for rules of the syntax.
     */
    readonly fields: readonly string[]
    /** What is wrong and how to fix it, in English. */
    readonly message: string
}

/**
 * What a validation did not check, and why. A minor release can add a
 * `code`.
 */
export interface XmlInvoiceUnchecked {
    /**
     * - `profile-schema`: the stricter schema of a Factur-X profile
     *   (BASIC, EXTENDED); the invoice is checked against EN 16931.
     * - `extended-rules`: the rules of the EXTENDED profile beyond EN 16931.
     * - `xrechnung-extension`: the rules of the XRechnung extension.
     * - `xrechnung-cvd`: the rules of the XRechnung CVD profile.
     * - `unknown-specification`: the specification identifier (BT-24) names
     *   no known profile; the invoice is checked against EN 16931.
     * - `newer-elements`: elements of newer CII versions than D16B in a
     *   BASIC or EXTENDED invoice, as ZUGFeRD 2.6 has them; `message` names
     *   them.
     * - `unused-elements`: the warnings about elements that EN 16931 does
     *   not use (UBL-CR and CII-SR).
     */
    readonly code:
        | 'profile-schema'
        | 'extended-rules'
        | 'xrechnung-extension'
        | 'xrechnung-cvd'
        | 'unknown-specification'
        | 'newer-elements'
        | 'unused-elements'
    readonly message: string
}

/** The findings of a validation of an EN 16931 invoice. */
export interface XmlInvoiceValidationReport {
    /** `valid` without errors; warnings may remain. */
    readonly status: 'valid' | 'invalid'
    readonly syntax: XmlInvoiceSyntax
    readonly profile: XmlInvoiceProfile | undefined
    /** The specification identifier (BT-24) as written. */
    readonly specificationId: string | undefined
    readonly rules: XmlInvoiceRuleSet
    /** In the order of the checks: structure, syntax, business rules. */
    readonly findings: readonly XmlInvoiceFinding[]
    readonly unchecked: readonly XmlInvoiceUnchecked[]
    /**
     * True if more findings were dropped after the first 1,000. An error
     * among them replaces the last warning, so `status` stays right.
     */
    readonly truncated: boolean
}

/** The result of `validateXmlInvoice()`. */
export type XmlInvoiceValidation =
    | XmlInvoiceValidationReport
    /**
     * MINIMUM and BASIC WL do not conform to EN 16931: they are no
     * complete invoices, so its rules do not apply.
     */
    | {
          readonly status: 'not-validatable'
          readonly syntax: XmlInvoiceSyntax
          readonly profile: 'MINIMUM' | 'BASIC WL'
          readonly specificationId: string
          readonly message: string
      }
    | Exclude<XmlInvoiceReading, { readonly status: 'ready' }>
