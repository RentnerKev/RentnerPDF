import type { ReactNode, RefObject } from 'react'
import type { XmlInvoice } from '../../../../invoice/Types/xml-invoice.types.ts'
import type { ViewerPart } from '../../PdfViewer/viewer-styles.ts'
import type { InvoiceAttachmentFile } from './invoice-attachment.types.ts'
import type { InvoicePages } from './invoice-comparison.types.ts'
import type { InvoiceValidationState } from './invoice-validation.types.ts'

/** A value of the invoice as the view shows it and as its XML has it. */
export interface InvoiceText {
    /** Formatted for reading, with the name beside a code. */
    readonly shown: string
    /** The character data of the XML, for the view of the original values. */
    readonly original: string
}

/**
 * A labelled entry of the invoice. Several values are lines of one entry,
 * such as those of an address.
 */
export interface InvoiceField {
    readonly label: string
    readonly values: readonly InvoiceText[]
    /** A file to save below the values. */
    readonly attachment?: InvoiceAttachmentFile
}

/** Fields under a heading of their own: a party or a payment means. */
export interface InvoiceFieldGroup {
    readonly title: string
    readonly fields: readonly InvoiceField[]
}

/** An invoice line (BG-25) in the table of line items. */
export interface InvoiceLineRow {
    readonly id: InvoiceText | undefined
    readonly name: InvoiceText | undefined
    readonly quantity: InvoiceText | undefined
    readonly price: InvoiceText | undefined
    /** VAT category code and rate. */
    readonly vat: InvoiceText | undefined
    readonly netAmount: InvoiceText | undefined
    /** What the table has no column for, shown on demand. */
    readonly details: readonly InvoiceField[]
}

/** A document-level allowance (BG-20) or charge (BG-21). */
export interface InvoiceAllowanceChargeRow {
    /** Tells an allowance from a charge, in the language of the viewer. */
    readonly kind: string
    readonly reason: InvoiceText | undefined
    /** Percentage and base amount. */
    readonly basis: InvoiceText | undefined
    readonly vat: InvoiceText | undefined
    readonly amount: InvoiceText | undefined
}

/** A VAT breakdown (BG-23). */
export interface InvoiceTaxRow {
    readonly category: InvoiceText | undefined
    readonly exemption: InvoiceText | undefined
    readonly rate: InvoiceText | undefined
    readonly taxableAmount: InvoiceText | undefined
    readonly taxAmount: InvoiceText | undefined
}

/**
 * The sections of the view in reading order. Each one leaves out what the
 * invoice does not contain, and the view leaves out an empty section.
 */
export interface InvoiceViewModel {
    readonly document: readonly InvoiceField[]
    readonly parties: readonly InvoiceFieldGroup[]
    readonly delivery: readonly InvoiceField[]
    readonly references: readonly InvoiceField[]
    readonly lines: readonly InvoiceLineRow[]
    readonly allowanceCharges: readonly InvoiceAllowanceChargeRow[]
    readonly taxBreakdown: readonly InvoiceTaxRow[]
    readonly totals: readonly InvoiceField[]
    readonly payment: readonly InvoiceField[]
    readonly paymentMeans: readonly InvoiceFieldGroup[]
    readonly notes: readonly InvoiceField[]
}

export type InvoiceSectionKey =
    | 'document'
    | 'parties'
    | 'delivery'
    | 'references'
    | 'lines'
    | 'allowanceCharges'
    | 'taxBreakdown'
    | 'totals'
    | 'payment'
    | 'notes'

export interface InvoiceViewProps {
    readonly part: ViewerPart
    readonly invoice: XmlInvoice
    /** The pages to compare the invoice with, absent for an XML file alone. */
    readonly pages?: InvoicePages
    /** The validation of the XML, absent where the view does not validate. */
    readonly validation?: InvoiceValidationState
    /** Leaves out the styles of the validation section. */
    readonly unstyled?: boolean
    readonly nonce?: string
    /**
     * Called when the code of a part of the view cannot be loaded, or when
     * the report of the validation or an embedded file cannot be saved.
     */
    readonly onError: (error: unknown) => void
}

export interface InvoiceViewLogicResult {
    readonly state: {
        readonly view: InvoiceViewModel
        /** Shows the values as the XML has them instead of formatted. */
        readonly original: boolean
        /** Indices of the line items whose details are open. */
        readonly expandedLines: ReadonlySet<number>
        /** Element IDs of the section headings, which name their tables. */
        readonly headingIds: Readonly<Record<InvoiceSectionKey, string>>
    }
    readonly handler: {
        readonly handleOriginalToggle: () => void
        readonly handleLineToggle: (index: number) => void
    }
}

/** What every part of the view needs to show its values. */
export interface InvoiceValueProps {
    readonly part: ViewerPart
    readonly original: boolean
}

export interface InvoiceTableProps {
    readonly part: ViewerPart
    /** The heading that names the table. */
    readonly headingId: string
    readonly isTotals?: boolean
    readonly children: ReactNode
}

export interface InvoiceTableLogicResult {
    readonly state: {
        /** The table is wider than its frame. */
        readonly isScrollable: boolean
    }
    readonly refs: {
        readonly frame: RefObject<HTMLDivElement | null>
    }
}
