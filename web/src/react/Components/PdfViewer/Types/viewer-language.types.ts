// The texts of the viewer. Each comment holds the English text, with the
// values of a function in braces; a test keeps it in step with the code.
import type { XmlInvoiceUnchecked } from '../../../../invoice/Types/xml-invoice-validation.types.ts'

/** Names by the code that an invoice has for them. */
export type PdfViewerCodeNames = Readonly<Record<string, string>>

/**
 * The name of a unit beside a quantity: one name, or one for each plural form
 * of the language as `Intl.PluralRules` tells them apart. `other` stands in
 * for a form that has none.
 */
export type PdfViewerUnitName =
    | string
    | (Readonly<
          Partial<Record<'zero' | 'one' | 'two' | 'few' | 'many', string>>
      > & { readonly other: string })

/** The pages, the toolbar, the search and the sidebar. */
interface ViewerShellTexts {
    /** PDF viewer */
    readonly title: string
    /** PDF preview */
    readonly previewTitle: string
    /** PDF pages */
    readonly viewport: string
    /** Page {page} */
    readonly page: (page: number) => string
    /** Go to page {page} */
    readonly goToPage: (page: number) => string
    /** {percent}% */
    readonly percent: (percent: number) => string

    /** Opening PDF… */
    readonly opening: string
    /** PDF loading progress */
    readonly progress: string
    /** Could not open the PDF. */
    readonly openFailed: string
    /** This PDF contains no pages. */
    readonly noPages: string
    /** Rendering PDF… */
    readonly pageLoading: string
    /** Could not render page {page}. */
    readonly pageFailed: (page: number) => string
    /** Password-protected PDF */
    readonly passwordForm: string
    /** PDF password */
    readonly passwordInput: string
    /** Incorrect password. Try again. */
    readonly passwordIncorrect: string
    /** Unlock PDF */
    readonly passwordButton: string

    /** PDF toolbar */
    readonly toolbar: string
    /** Page navigation */
    readonly navigation: string
    /** Previous page */
    readonly previousPageButton: string
    /** Next page */
    readonly nextPageButton: string
    /** Page number */
    readonly pageInput: string
    /** of {count}; the count is 0 while no document is open */
    readonly pageCount: (count: number) => string
    /** Zoom */
    readonly zoom: string
    /** Zoom out */
    readonly zoomOutButton: string
    /** Zoom in */
    readonly zoomInButton: string
    /** Zoom level */
    readonly zoomLevel: string
    /** PDF tools */
    readonly tools: string
    /** Toggle sidebar */
    readonly sidebarButton: string
    /** Sidebar */
    readonly sidebarButtonText: string
    /** Search PDF */
    readonly searchButton: string
    /** Search */
    readonly searchButtonText: string
    /** Rotate clockwise */
    readonly rotateButton: string
    /** Rotate */
    readonly rotateButtonText: string
    /** Download PDF */
    readonly downloadButton: string
    /** Download */
    readonly downloadButtonText: string
    /** Print PDF */
    readonly printButton: string
    /** Print */
    readonly printButtonText: string
    /** PDF print preview */
    readonly printFrame: string
    /** Enter fullscreen */
    readonly fullscreenButton: string
    /** Fullscreen */
    readonly fullscreenButtonText: string
    /** Exit fullscreen */
    readonly exitFullscreenButton: string
    /** Exit fullscreen */
    readonly exitFullscreenButtonText: string
    /** Page layout */
    readonly pageModeSelect: string
    /** Single page */
    readonly singlePage: string
    /** Two-page spread */
    readonly pageSpread: string
    /** Theme */
    readonly themeSelect: string
    /** Auto */
    readonly themeAuto: string
    /** Light */
    readonly themeLight: string
    /** Dark */
    readonly themeDark: string

    /** PDF search */
    readonly searchBar: string
    /** Find in document */
    readonly searchInput: string
    /** Previous match */
    readonly previousMatchButton: string
    /** Next match */
    readonly nextMatchButton: string
    /** Close search */
    readonly closeSearchButton: string
    /** {match} of {count}; the count ends in "+" when there can be more */
    readonly matchCount: (match: number, count: string) => string
    /** No matches */
    readonly noMatches: string
    /** Searching… */
    readonly searching: string
    /** (partial) */
    readonly searchPartial: string

    /** PDF sidebar */
    readonly sidebar: string
    /** Sidebar view */
    readonly sidebarTabs: string
    /** Thumbnails */
    readonly thumbnailsTab: string
    /** Outline */
    readonly outlineTab: string
    /** Comments */
    readonly commentsTab: string
    /** Export */
    readonly exportTab: string
    /** Invoice */
    readonly invoiceTab: string
    /** Page thumbnails */
    readonly thumbnailList: string
    /** PDF outline */
    readonly outlineList: string
    /** Expand {title} */
    readonly expandOutline: (title: string) => string
    /** Collapse {title} */
    readonly collapseOutline: (title: string) => string
    /** Loading outline… */
    readonly outlineLoading: string
    /** Could not load the outline. */
    readonly outlineFailed: string
    /** This PDF has no outline. */
    readonly noOutline: string

    /** Elements on page {page} */
    readonly pageElements: (page: number) => string
    /** Element */
    readonly pageElement: string
}

/** The sidebar tab that exports pages and merges PDFs. */
interface ViewerExportTexts {
    /** The pages of an encrypted PDF cannot be exported. */
    readonly exportEncrypted: string
    /** Selected pages */
    readonly exportControls: string
    /** Select all pages */
    readonly selectPagesButton: string
    /** All */
    readonly selectPagesButtonText: string
    /** Clear selection */
    readonly clearPagesButton: string
    /** None */
    readonly clearPagesButtonText: string
    /** Move selected pages up */
    readonly movePagesUpButton: string
    /** Move selected pages down */
    readonly movePagesDownButton: string
    /** Rotate selected pages clockwise */
    readonly rotatePagesButton: string
    /** Pages to export */
    readonly pageList: string
    /** Page {page}, turned by {degrees}° */
    readonly turnedPage: (page: number, degrees: number) => string
    /** Export all pages */
    readonly exportPagesButton: string
    /** Export 1 page, Export {count} pages */
    readonly exportSelectedPages: (count: number) => string
    /** Merge {count} PDFs */
    readonly mergeFiles: (count: number) => string
    /** {selected} of 1 page selected, {selected} of {count} pages selected */
    readonly pagesSelected: (selected: number, count: number) => string
    /** No pages selected */
    readonly noPagesSelected: string
    /** Page {page} is now number {place} */
    readonly pageMoved: (page: number, place: number) => string
    /** {count} pages moved up */
    readonly pagesMovedUp: (count: number) => string
    /** {count} pages moved down */
    readonly pagesMovedDown: (count: number) => string
    /** Page {page} is turned by {degrees}° */
    readonly pageTurned: (page: number, degrees: number) => string
    /** {count} pages turned by 90° */
    readonly pagesTurned: (count: number) => string
    /** Could not export the pages. */
    readonly exportFailed: string
    /** The PDFs are too large to merge. */
    readonly mergeTooLarge: string
    /** {name} is damaged or encrypted and cannot be merged. */
    readonly mergeDamaged: (name: string) => string
    /** PDFs to merge */
    readonly mergeList: string
    /** This document */
    readonly thisDocument: string
    /** Move {name} up */
    readonly moveFileUpButton: (name: string) => string
    /** Move {name} down */
    readonly moveFileDownButton: (name: string) => string
    /** Remove {name} */
    readonly removeFileButton: (name: string) => string
    /** PDFs to add */
    readonly addFilesInput: string
    /** Add PDFs */
    readonly addFilesButton: string
    /** {name} added */
    readonly fileAdded: (name: string) => string
    /** {count} PDFs added */
    readonly filesAdded: (count: number) => string
    /** {name} is now number {place} */
    readonly fileMoved: (name: string, place: number) => string
    /** {name} removed */
    readonly fileRemoved: (name: string) => string
}

/** The sidebar tab with highlights and comments, and those on the pages. */
interface ViewerAnnotationTexts {
    /** Add to the page */
    readonly annotationControls: string
    /** Highlight the selected text */
    readonly highlightButton: string
    /** Highlight */
    readonly highlightButtonText: string
    /** Add a comment */
    readonly commentButton: string
    /** Comment */
    readonly commentButtonText: string
    /** Highlights and comments */
    readonly annotationList: string
    /** {count} in the downloaded PDF */
    readonly annotationCount: (count: number) => string
    /** No highlights or comments yet */
    readonly noAnnotations: string
    /** Highlight, page {page} */
    readonly highlightLink: (page: number) => string
    /** Comment, page {page} */
    readonly commentLink: (page: number) => string
    /** Remove highlight on page {page} */
    readonly removeHighlight: (page: number) => string
    /** Remove comment on page {page} */
    readonly removeComment: (page: number) => string
    /** Comment on page {page} */
    readonly commentInput: (page: number) => string
    /** Write a comment */
    readonly commentPlaceholder: string
    /** Comment: {text} */
    readonly pageComment: (text: string) => string
    /** Comment: no text yet */
    readonly emptyComment: string
    /** Highlighted text on page {pages}; the English text lists them as "1, 2" */
    readonly highlightAdded: (pages: readonly number[]) => string
    /** Added a comment on page {page} */
    readonly commentAdded: (page: number) => string
    /** Removed the highlight on page {page} */
    readonly highlightRemoved: (page: number) => string
    /** Removed the comment on page {page} */
    readonly commentRemoved: (page: number) => string
    /** Select text on a page or search for it first */
    readonly selectText: string
    /** Click the place for the comment on a page */
    readonly placeComment: string
}

/** What the invoice tab says, apart from the data. */
interface ViewerInvoiceTexts {
    /** Invoice data */
    readonly invoicePanel: string
    /** Reading the invoice data… */
    readonly invoiceLoading: string
    /** This PDF contains no invoice data. */
    readonly invoiceAbsent: string
    /** The viewer cannot show this kind of invoice data. */
    readonly invoiceUnsupported: string
    /** The invoice data of this PDF is damaged. */
    readonly invoiceDamaged: string
    /** Could not read the invoice data. */
    readonly invoiceFailed: string
    /** The invoice data uses the encoding {encoding}, which is not supported. */
    readonly invoiceEncoding: (encoding: string) => string
    /** Reading the XML file… */
    readonly xmlLoading: string
    /** This XML file contains no invoice that the viewer can show. */
    readonly xmlUnsupported: string
    /** This XML file is damaged. */
    readonly xmlDamaged: string
    /** Could not read the XML file. */
    readonly xmlFailed: string
    /** This XML file uses the encoding {encoding}, which is not supported. */
    readonly xmlEncoding: (encoding: string) => string
    /** Show original values */
    readonly originalValuesButton: string
    /** Download XML */
    readonly downloadInvoiceButton: string
    /** Download PDF */
    readonly downloadInvoicePdfButton: string
    /** Download report */
    readonly downloadInvoiceReportButton: string
    /** Download {name}; the result contains the name as it is, once */
    readonly downloadInvoiceAttachmentButton: (name: string) => string
    /** attachment; names a file without a name, before its extension */
    readonly attachmentName: string
    /** Could not save this file: its content is damaged. */
    readonly attachmentDamaged: string

    /** Comparison with the pages */
    readonly comparison: string
    /** A heuristic look for these values in the text of the pages. It can miss a value or find it in the wrong place, and it does not replace a validation of the invoice. */
    readonly comparisonNote: string
    /** Reading the text of the pages… */
    readonly comparisonReading: string
    /** Could not read the text of the pages. */
    readonly comparisonFailed: string
    /** Matches */
    readonly statusMatch: string
    /** Differs */
    readonly statusDifferent: string
    /** Not found */
    readonly statusMissing: string
    /** Not comparable */
    readonly statusUnclear: string
    /** {count} matching */
    readonly matchingValues: (count: number) => string
    /** {count} different */
    readonly differentValues: (count: number) => string
    /** {count} not found */
    readonly missingValues: (count: number) => string
    /** {count} not comparable */
    readonly unclearValues: (count: number) => string
    /** {label} on page {page} */
    readonly valueOnPage: (label: string, page: number) => string
    /** and; joins the last two entries of a list */
    readonly and: string
    /** “{value}” */
    readonly quoted: (value: string) => string
    /** The page shows {values}., The pages show {values}.; the values are a list in quotes */
    readonly otherValues: (values: string, pages: number) => string
    /** The pages show it and {values} under the same label. */
    readonly valueAndOthers: (values: string) => string
    /** The pages show {values}, which can be read in more than one way. */
    readonly ambiguousValues: (values: string) => string
    /** The invoice data has no decimal number here. */
    readonly noNumber: string
    /** The invoice data has no date of the calendar here. */
    readonly noDate: string
    /** The pages have no text to compare, as in a scan. */
    readonly noPageText: string
    /** It is too short to look for without a label beside it. */
    readonly shortValue: string
    /** It is not found. Page {pages} has no text to compare., It is not found. Pages {pages} have no text to compare.; the English text lists them as "1, 2 and 4" */
    readonly notFoundWithoutText: (pages: readonly number[]) => string

    /** Validation */
    readonly validation: string
    /** A technical check of the XML against the rules of EN 16931 and, for XRechnung, of XRechnung 3.0.2. It is not a legal or tax assessment of the invoice. */
    readonly validationNote: string
    /** Validating the invoice… */
    readonly validating: string
    /** Could not validate the invoice. */
    readonly validationFailed: string
    /** The validation could not read the XML. */
    readonly validationUnreadable: string
    /** Valid: no errors or warnings. */
    readonly valid: string
    /** Valid with 1 warning., Valid with {warnings} warnings. */
    readonly validWithWarnings: (warnings: number) => string
    /** Invalid: 1 error., Invalid: {errors} errors, {warnings} warnings. */
    readonly invalid: (errors: number, warnings: number) => string
    /** Not validatable. {message}; the profile is `MINIMUM` or `BASIC WL` */
    readonly notValidatable: (profile: string) => string
    /** Rules */
    readonly rules: string
    /** Unknown */
    readonly unknownProfile: string
    /** Not checked */
    readonly notChecked: string
    /**
     * What a validation did not check, by its code, instead of the English
     * sentence of the validation. The names of the elements follow the text
     * of `newer-elements`, after a colon.
     */
    readonly uncheckedParts: Readonly<
        Record<XmlInvoiceUnchecked['code'], string>
    >
    /** The validation found more than the 1,000 findings listed here. */
    readonly findingsTruncated: string
    /** Errors */
    readonly errors: string
    /** Warnings */
    readonly warnings: string
    /** Line {line}, column {column} */
    readonly findingPosition: (line: number, column: number) => string
    /** {rule} in {section} */
    readonly findingInSection: (rule: string, section: string) => string
}

/** The names of the invoice data, with the terms of EN 16931. */
interface ViewerInvoiceTerms {
    /** Document */
    readonly document: string
    /** Invoice number */
    readonly invoiceNumber: string
    /** Document type */
    readonly documentType: string
    /** Invoice type codes (UNTDID 1001). */
    readonly documentTypes: PdfViewerCodeNames
    /** Issue date */
    readonly issueDate: string
    /** Invoicing period */
    readonly invoicingPeriod: string
    /** from; before the start of a period without an end */
    readonly from: string
    /** until; before the end of a period without a start */
    readonly until: string
    /** VAT point date */
    readonly taxPointDate: string
    /** VAT point date code */
    readonly taxPointDateCode: string
    /** Currency */
    readonly currency: string
    /** VAT accounting currency */
    readonly taxCurrency: string
    /** Profile */
    readonly profile: string
    /** Business process */
    readonly businessProcess: string
    /** Syntax */
    readonly syntax: string
    /** The syntaxes of EN 16931: `cii`, `ubl-invoice` and `ubl-credit-note`. */
    readonly syntaxes: PdfViewerCodeNames

    /** Parties */
    readonly parties: string
    /** Seller */
    readonly seller: string
    /** Buyer */
    readonly buyer: string
    /** Payee */
    readonly payee: string
    /** Seller's tax representative */
    readonly taxRepresentative: string
    /** Name */
    readonly partyName: string
    /** Trading name */
    readonly tradingName: string
    /** Address */
    readonly address: string
    /** Identifier */
    readonly identifier: string
    /** scheme; before the scheme of an identifier */
    readonly scheme: string
    /** VAT ID */
    readonly vatId: string
    /** Tax number */
    readonly taxRegistrationId: string
    /** Legal registration */
    readonly legalRegistrationId: string
    /** Legal information */
    readonly legalInformation: string
    /** Electronic address */
    readonly electronicAddress: string
    /** Contact */
    readonly contact: string
    /** Seller name */
    readonly sellerName: string
    /** Buyer name */
    readonly buyerName: string
    /** Seller VAT ID */
    readonly sellerVatId: string
    /** Buyer VAT ID */
    readonly buyerVatId: string
    /** Tax representative VAT ID */
    readonly taxRepresentativeVatId: string

    /** Delivery */
    readonly delivery: string
    /** Deliver to */
    readonly deliverTo: string
    /** Location */
    readonly location: string
    /** Delivery date */
    readonly deliveryDate: string

    /** References */
    readonly references: string
    /** Buyer reference */
    readonly buyerReference: string
    /** Project */
    readonly project: string
    /** Contract */
    readonly contract: string
    /** Purchase order */
    readonly purchaseOrder: string
    /** Sales order */
    readonly salesOrder: string
    /** Receiving advice */
    readonly receivingAdvice: string
    /** Despatch advice */
    readonly despatchAdvice: string
    /** Tender or lot */
    readonly tenderOrLot: string
    /** Invoiced object */
    readonly invoicedObject: string
    /** Accounting reference */
    readonly accountingReference: string
    /** Preceding invoice */
    readonly precedingInvoice: string
    /** of; between the number and the date of a preceding invoice */
    readonly dated: string
    /** Supporting document */
    readonly supportingDocument: string

    /** Line items */
    readonly lineItems: string
    /** No. */
    readonly position: string
    /** Item */
    readonly item: string
    /** Quantity */
    readonly quantity: string
    /** Unit price */
    readonly unitPrice: string
    /** Net amount */
    readonly netAmount: string
    /** per; between a price and its base quantity */
    readonly per: string
    /** Units of measure (UN/ECE Recommendations 20 and 21). */
    readonly units: Readonly<Record<string, PdfViewerUnitName>>
    /** Details */
    readonly details: string
    /** Description */
    readonly itemDescription: string
    /** Note */
    readonly note: string
    /** Seller's item ID */
    readonly sellerItemId: string
    /** Buyer's item ID */
    readonly buyerItemId: string
    /** Standard ID */
    readonly standardId: string
    /** Classification */
    readonly classification: string
    /** Country of origin */
    readonly originCountry: string
    /** Attribute */
    readonly attribute: string
    /** Order line */
    readonly orderLine: string
    /** Object identifier */
    readonly objectId: string
    /** Gross price */
    readonly grossPrice: string
    /** Price discount */
    readonly priceDiscount: string
    /** VAT exemption */
    readonly exempt: string

    /** Allowances and charges */
    readonly allowancesCharges: string
    /** Allowance */
    readonly allowance: string
    /** Charge */
    readonly charge: string
    /** Type; the column that tells allowances from charges */
    readonly chargeKind: string
    /** Reason */
    readonly reason: string
    /** Basis; the column with the percentage and its base amount */
    readonly basis: string
    /** of; between a percentage and its base amount */
    readonly percentageOf: string
    /** VAT */
    readonly tax: string
    /** Amount */
    readonly amount: string

    /** VAT breakdown */
    readonly taxBreakdown: string
    /** Category */
    readonly taxCategory: string
    /** VAT categories (UNTDID 5305). */
    readonly taxCategories: PdfViewerCodeNames
    /** Rate */
    readonly rate: string
    /** Taxable amount */
    readonly taxableAmount: string
    /** VAT amount */
    readonly taxAmount: string
    /** VAT rate */
    readonly taxRate: string
    /** Taxable amount at {rate} */
    readonly taxableAmountAt: (rate: string) => string
    /** VAT at {rate} */
    readonly taxAmountAt: (rate: string) => string

    /** Totals */
    readonly totals: string
    /** Sum of line net amounts */
    readonly lineNetAmount: string
    /** Allowances */
    readonly allowanceTotal: string
    /** Charges */
    readonly chargeTotal: string
    /** Total without VAT */
    readonly taxExclusive: string
    /** VAT */
    readonly taxTotal: string
    /** VAT in accounting currency */
    readonly taxInTaxCurrency: string
    /** Total with VAT */
    readonly taxInclusive: string
    /** Paid in advance */
    readonly prepaidAmount: string
    /** Rounding */
    readonly roundingAmount: string
    /** Amount due */
    readonly payableAmount: string

    /** Payment */
    readonly payment: string
    /** Payment terms */
    readonly paymentTerms: string
    /** Due date */
    readonly dueDate: string
    /** Payment reference */
    readonly paymentReference: string
    /** Mandate reference */
    readonly mandateReference: string
    /** Creditor ID */
    readonly creditorId: string
    /** Debited account */
    readonly debitedAccount: string
    /** Payment means */
    readonly paymentMeans: string
    /** Means */
    readonly paymentMeansType: string
    /** Payment means codes (UNTDID 4461). */
    readonly paymentMeansTypes: PdfViewerCodeNames
    /** Information */
    readonly paymentInformation: string
    /** Account */
    readonly account: string
    /** Account name */
    readonly accountName: string
    /** BIC */
    readonly bic: string
    /** IBAN */
    readonly iban: string
    /** Card number */
    readonly cardNumber: string
    /** Card holder */
    readonly cardHolder: string

    /** Notes */
    readonly notes: string
}

/**
 * Every text of the viewer: a text, a function of the values in it, or
 * names by code. A text of an element has the name of its part, as in
 * `classNames`; `Text` follows the name for the visible text of a button
 * whose accessible name says more.
 */
export interface PdfViewerTexts
    extends
        ViewerShellTexts,
        ViewerExportTexts,
        ViewerAnnotationTexts,
        ViewerInvoiceTexts,
        ViewerInvoiceTerms {}

/**
 * The language of a viewer, such as `viewerGerman`. A text or name that is
 * missing stays in English.
 */
export interface PdfViewerLanguage extends Partial<
    Omit<PdfViewerTexts, 'uncheckedParts'>
> {
    /**
     * The BCP 47 tag of the language, such as `de` or `de-CH`. It becomes
     * the `lang` of the viewer and formats the numbers and dates of an
     * invoice. Without it, or with one that is not valid, they are English
     * and the viewer has no `lang`.
     */
    readonly locale?: string
    readonly uncheckedParts?: Partial<PdfViewerTexts['uncheckedParts']>
}

/** The keys of the texts and functions, without the names by code. */
export type PdfViewerTextKey = {
    [Key in keyof PdfViewerTexts]: PdfViewerTexts[Key] extends
        string | ((...values: never[]) => string)
        ? Key
        : never
}[keyof PdfViewerTexts]

/** The values that a text takes. */
export type PdfViewerTextValues<Key extends PdfViewerTextKey> =
    PdfViewerTexts[Key] extends (...values: infer Values) => string
        ? Values
        : []

/** Returns a text in the language of the viewer, or else the English one. */
export interface ViewerText {
    <Key extends PdfViewerTextKey>(
        key: Key,
        english: string,
        ...values: PdfViewerTextValues<Key>
    ): string
    readonly language: PdfViewerLanguage
    /** The `lang` of the texts, for a language with a valid locale. */
    readonly lang: string | undefined
    /** Formats numbers and dates. */
    readonly locale: string
}

/**
 * A text that waits for its language: a message in a state follows a
 * change of the language like every other text.
 */
export type ViewerMessage = (text: ViewerText) => string
