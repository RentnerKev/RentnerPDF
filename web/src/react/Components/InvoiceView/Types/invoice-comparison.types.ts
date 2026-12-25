import type { XmlInvoice } from '../../../../invoice/Types/xml-invoice.types.ts'
import type { PdfTextRun } from '../../../../viewer/core.ts'
import type { ViewerInvoiceTabProps } from '../../PdfViewer/Types/viewer.types.ts'
import type {
    ViewerMessage,
    ViewerText,
} from '../../PdfViewer/Types/viewer-language.types.ts'
import type { ViewerAnnotation } from '../../PdfViewer/Types/viewer-annotations.types.ts'
import type { InvoiceText, InvoiceValueProps } from './invoice-view.types.ts'

/**
 * The pages of the PDF that holds the invoice. Invoice data without pages,
 * such as an XML file of its own, has nothing to compare.
 */
export type InvoicePages = Pick<
    ViewerInvoiceTabProps,
    'document' | 'goToPage' | 'onMarks' | 'onError'
>

/**
 * How a value of the invoice data compares with the text of the pages:
 * the same, another value in its place, not on the pages, or not reliably
 * comparable.
 */
export type InvoiceComparisonStatus =
    'match' | 'different' | 'missing' | 'unclear'

/** What a value is, which decides how the pages may write it. */
export type InvoiceValueKind =
    /** An invoice number: letters, digits and the joiners `-/_.`. */
    | 'identifier'
    /** A party name, which may wrap onto the next line. */
    | 'name'
    /** A VAT identifier or an IBAN, often written in groups. */
    | 'account'
    | 'date'
    | 'amount'
    /** A percentage, such as a VAT rate. */
    | 'rate'

/**
 * What a label on the pages can name. One label can name several values,
 * such as "Total" for the total with VAT and the amount due.
 */
export type InvoiceLabelTarget =
    | 'number'
    | 'issueDate'
    | 'dueDate'
    | 'vatId'
    | 'iban'
    | 'lineNet'
    | 'allowances'
    | 'charges'
    | 'taxExclusive'
    | 'taxTotal'
    | 'taxInclusive'
    | 'prepaid'
    | 'rounding'
    | 'payable'
    | 'taxableAmount'
    | 'taxAmount'
    | 'rate'

/** A label of the pages in German or English. */
export interface InvoiceLabel {
    /** Matches the folded text of the label. */
    readonly pattern: RegExp
    /**
     * A short or common word, such as "Total" or "Datum", counts as a label
     * only where it starts a line or a cell, and with no other words in it.
     */
    readonly isGeneric?: true
    readonly names: readonly InvoiceLabelTarget[]
}

/** How the view shows a compared value, once it knows its language. */
export type InvoiceComparedText = (text: ViewerText) => InvoiceText | undefined

/** A value of the invoice data that the comparison looks for. */
export interface InvoiceComparedValue {
    /** Stable for the invoice, such as `taxBreakdown.0.rate`. */
    readonly key: string
    readonly label: ViewerMessage
    readonly kind: InvoiceValueKind
    readonly target: InvoiceLabelTarget | undefined
    /** The value of the XML, as the reader gives it. */
    readonly value: string
    readonly text: InvoiceComparedText
}

/** The text of a page as the comparison reads it. */
export interface InvoicePageText {
    readonly page: number
    readonly runs: readonly PdfTextRun[]
    /**
     * The runs joined as the search joins them, with a tab between distant
     * parts of a line, such as the cells of a table.
     */
    readonly source: string
    /** Where each run starts in `source`. */
    readonly starts: readonly number[]
    /**
     * `source` in lower case and compatibility form, with one kind of dash
     * and space; lines and tabs stay.
     */
    readonly text: string
    /** For each character of `text`, where it comes from in `source`. */
    readonly offsets: readonly number[]
}

/** A value on a page: part of its folded text. */
export interface InvoicePagePlace {
    readonly page: number
    readonly start: number
    readonly end: number
    /** As the page writes it. */
    readonly shown: string
}

/** A place to go to: the top left of a value on a page. */
export interface InvoiceJump {
    readonly page: number
    readonly top: number
    readonly left: number
}

/**
 * The outcome for one value of the invoice data. It does not depend on the
 * language of the viewer, which only names and formats it.
 */
export interface InvoiceComparedField {
    readonly key: string
    readonly label: ViewerMessage
    readonly text: InvoiceComparedText
    readonly status: InvoiceComparisonStatus
    /** What the pages show instead, or why the value is not comparable. */
    readonly detail: ViewerMessage | undefined
    /** One place per page that shows the value or what stands in its place. */
    readonly jumps: readonly InvoiceJump[]
}

/** The values of an invoice compared with its pages, and their marks. */
export interface InvoiceComparison {
    /** Those that differ or are unclear first, else in reading order. */
    readonly fields: readonly InvoiceComparedField[]
    readonly marks: readonly ViewerAnnotation[]
}

export interface InvoiceComparisonProps extends InvoiceValueProps {
    readonly invoice: XmlInvoice
    readonly pages: InvoicePages
}

/** The comparison while the pages are read, and after. */
export type InvoiceComparisonState =
    | { readonly status: 'reading' | 'failed' }
    | { readonly status: 'ready'; readonly result: InvoiceComparison }

export interface InvoiceComparisonLogicResult {
    readonly state: {
        readonly comparison: InvoiceComparisonState
        /** How far the comparison is, or how many values have each status. */
        readonly summary: string
        readonly headingId: string
    }
    readonly handler: {
        readonly handleJump: (jump: InvoiceJump) => void
    }
}

/** A value on a page and what it can mean, one reading for an unambiguous one. */
export interface PageToken {
    readonly start: number
    readonly end: number
    readonly readings: readonly string[]
    /**
     * The amount that ends with this one where a space or an apostrophe
     * groups its thousands, as `1 234,56` does with `234,56`.
     */
    readonly grouped?: PageToken
}

/** The value of a kind that a label shows, in canonical form. */
export interface LabelledValue {
    readonly label: InvoiceLabel
    readonly place: InvoicePagePlace
    readonly readings: readonly string[]
    /**
     * Further values that the label names, each at its own place: the later
     * dates in the cell of a label of the due date, or the amount with the
     * thousands before this one.
     */
    readonly further?: readonly PageToken[]
}

/** The values of a page, and the labels with the values they show. */
export interface PageValues {
    readonly page: InvoicePageText
    readonly tokens: Readonly<
        Record<'amount' | 'rate' | 'date', readonly PageToken[]>
    >
    readonly labelled: ReadonlyMap<InvoiceValueKind, readonly LabelledValue[]>
}

/** What the pages say about one value. */
export interface Evidence {
    readonly same: InvoicePagePlace[]
    readonly differs: InvoicePagePlace[]
    /** Another value under a label that can name several. */
    readonly mayDiffer: InvoicePagePlace[]
    readonly ambiguous: InvoicePagePlace[]
    readonly found: InvoicePagePlace[]
}
