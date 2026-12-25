import type {
    XmlInvoiceFinding,
    XmlInvoiceValidation,
} from '../../../../invoice/Types/xml-invoice-validation.types.ts'
import type { PdfInvoiceFile } from '../../../../viewer/core.ts'
import type { ViewerPart } from '../../PdfViewer/viewer-styles.ts'
import type {
    InvoiceSectionKey,
    InvoiceViewModel,
} from './invoice-view.types.ts'

/**
 * A validation as far as its verdict goes: while it runs, after it failed,
 * and then its result as `validateXmlInvoice()` returns it.
 */
export type InvoiceValidationOutcome =
    | { readonly status: 'validating' | 'failed' }
    | { readonly status: 'ready'; readonly result: XmlInvoiceValidation }

/**
 * The validation of the XML that the tab shows. A result comes with the
 * file it checked, so that a report can save it as it is.
 */
export type InvoiceValidationState =
    | { readonly status: 'validating' | 'failed' }
    | {
          readonly status: 'ready'
          readonly result: XmlInvoiceValidation
          readonly file: PdfInvoiceFile
          /** The name of the PDF that holds the XML; none for an XML source. */
          readonly pdfName: string | undefined
      }

/**
 * What the tab says about the invoice: valid without findings, valid with
 * warnings, invalid, not validatable for its profile, or nothing yet.
 */
export type InvoiceVerdict =
    | 'validating'
    | 'failed'
    | 'valid'
    | 'warnings'
    | 'invalid'
    | 'not-validatable'

/** The validation section of the invoice view, which loads on demand. */
export interface InvoiceValidationProps {
    readonly part: ViewerPart
    readonly validation: InvoiceValidationState
    /** The sections of the view that a finding can point to. */
    readonly view: InvoiceViewModel
    readonly headingIds: Readonly<Record<InvoiceSectionKey, string>>
    /** The section brings its styles, as the tab brings its own. */
    readonly unstyled: boolean
    readonly nonce: string | undefined
    readonly onError: (error: unknown) => void
}

/** A section of the view that shows a business term of a finding. */
export interface InvoiceFindingTarget {
    readonly title: string
    readonly headingId: string
}

/** A finding as the list shows it. */
export interface InvoiceFindingItem {
    /** Its place among the findings of the validation. */
    readonly key: number
    readonly finding: XmlInvoiceFinding
    /** The line and column of the XML. */
    readonly position: string
    /** The shown sections with its business terms, in their order. */
    readonly targets: readonly InvoiceFindingTarget[]
}

/** The findings of one severity, errors before warnings. */
export interface InvoiceFindingGroup {
    readonly severity: XmlInvoiceFinding['severity']
    /** Such as `Errors (3)`. */
    readonly title: string
    /** Open at first: the errors, or the warnings of a valid invoice. */
    readonly isOpen: boolean
    readonly findings: readonly InvoiceFindingItem[]
}

/** What the validation did not check, in a sentence. */
export interface InvoiceUncheckedPart {
    readonly message: string
    /** The language of the viewer has no text for it. */
    readonly isEnglish: boolean
}

/** A labelled fact of the validation, such as the profile. */
export interface InvoiceValidationDetail {
    readonly label: string
    readonly value: string
}

export interface InvoiceValidationLogicResult {
    readonly state: {
        readonly headingId: string
        readonly verdict: InvoiceVerdict
        /** The verdict in a sentence, with the number of findings. */
        readonly summary: string
        /** The profile, the syntax and the rules that were checked. */
        readonly details: readonly InvoiceValidationDetail[]
        /** What the validation did not check. */
        readonly unchecked: readonly InvoiceUncheckedPart[]
        /** More findings than the list holds. */
        readonly isTruncated: boolean
        readonly groups: readonly InvoiceFindingGroup[]
        /** A result to save as a report. */
        readonly canDownloadReport: boolean
    }
    readonly handler: {
        /** Saves the report of the validation as JSON. */
        readonly handleDownloadReport: () => void
        /** Moves the focus to a section of the view, by its heading. */
        readonly handleShowSection: (
            event: { readonly currentTarget: unknown },
            headingId: string,
        ) => void
    }
}
