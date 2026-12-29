// The types of received invoices are stable (SemVer). They share none with
// the experimental input of createInvoice(), so that it can change without
// them.

/**
 * The XML of an invoice: text, or bytes such as the file of an upload or the
 * `xml` of `getInvoiceFile()`.
 */
export type XmlInvoiceSource = string | Uint8Array | ArrayBuffer

/**
 * Resource limits of `readXmlInvoice()` and
 * `validateXmlInvoice()`. Absent fields keep
 * their defaults; `Infinity` lifts one. Besides, the model of the invoice
 * may take at most sixteen bytes per byte of the XML as `maxInputBytes`
 * counts it: the paths of its values and its repeated parts, such as the
 * lines.
 */
export interface XmlInvoiceLimits {
    /** Bytes of the XML, or UTF-16 code units of a string. Default 32 MiB. */
    readonly maxInputBytes?: number
    /** Nesting depth of elements, the root element counted as 1. Default 64. */
    readonly maxDepth?: number
    /** Elements in the document. Default 1,000,000. */
    readonly maxElements?: number
    /** Attributes in the document, namespace declarations included. Default 1,000,000. */
    readonly maxAttributes?: number
}

/** Options of `readXmlInvoice()` and `validateXmlInvoice()`. */
export interface XmlInvoiceReadOptions {
    readonly limits?: XmlInvoiceLimits
    /**
     * Browsers: the URL of a directory with a copy of the package's
     * `dist/wasm/pkg/`, such as `'/rentnerpdf/'`, which holds the reader's
     * `rentnerpdf_invoice.wasm`. A relative URL resolves against the page.
     * Node.js and Bun read with the native addon when it is installed.
     */
    readonly assetBaseUrl?: string | URL
}

/**
 * The syntax of EN 16931 that the XML uses: Cross Industry
 * Invoice (Factur-X, ZUGFeRD 2.x and XRechnung CII) or a UBL 2.1 invoice or
 * credit note.
 */
export type XmlInvoiceSyntax = 'cii' | 'ubl-invoice' | 'ubl-credit-note'

/**
 * A known profile, recognized by the specification identifier (BT-24). A
 * minor release can recognize more of them.
 */
export type XmlInvoiceProfile =
    'MINIMUM' | 'BASIC WL' | 'BASIC' | 'EN 16931' | 'EXTENDED' | 'XRECHNUNG'

/** Where an element of the XML starts. */
export interface XmlInvoiceLocation {
    /** One-based line of the start tag. */
    readonly line: number
    /** One-based column of the `<` of the start tag, in UTF-16 code units. */
    readonly column: number
    /**
     * Path of the element with the qualified names of the XML and the
     * one-based position among siblings of the same name, for example
     * `/rsm:CrossIndustryInvoice[1]/rsm:ExchangedDocument[1]/ram:ID[1]`.
     * A value of an attribute adds `/@name`.
     */
    readonly path: string
}

/**
 * A value of the XML: of an element, or of an attribute,
 * which has the location of its element and an `@name` step in its path.
 */
export interface XmlInvoiceValue extends XmlInvoiceLocation {
    /**
     * The value without surrounding white space. Dates of the CII format 102
     * (YYYYMMDD) are given as YYYY-MM-DD.
     */
    readonly value: string
    /** The original character data, with its references resolved. */
    readonly text: string
}

/** An amount and its `currencyID`. */
export interface XmlInvoiceAmount extends XmlInvoiceValue {
    readonly currency: XmlInvoiceValue | undefined
}

/** A quantity and its unit of measure. */
export interface XmlInvoiceQuantity extends XmlInvoiceValue {
    readonly unitCode: XmlInvoiceValue | undefined
}

/** An identifier and its scheme, for example a GLN and '0088'. */
export interface XmlInvoiceIdentifier extends XmlInvoiceValue {
    readonly scheme: XmlInvoiceValue | undefined
}

/**
 * An item classification identifier (BT-158) with its list
 * as scheme and the version of the list.
 */
export interface XmlInvoiceClassification extends XmlInvoiceIdentifier {
    readonly schemeVersion: XmlInvoiceValue | undefined
}

/** A date and, in CII, its format code. */
export interface XmlInvoiceDate extends XmlInvoiceValue {
    readonly format: XmlInvoiceValue | undefined
}

/** A Base64 attachment of a supporting document. */
export interface XmlInvoiceBinaryObject extends XmlInvoiceValue {
    readonly mimeCode: XmlInvoiceValue | undefined
    readonly filename: XmlInvoiceValue | undefined
}

/** Postal address (BG-5, BG-8, BG-12, BG-15). */
export interface XmlInvoiceAddress extends XmlInvoiceLocation {
    readonly line1: XmlInvoiceValue | undefined
    readonly line2: XmlInvoiceValue | undefined
    /** BT-162 and its counterparts. */
    readonly line3: XmlInvoiceValue | undefined
    readonly city: XmlInvoiceValue | undefined
    readonly postalCode: XmlInvoiceValue | undefined
    /** Country subdivision (BT-39 and its counterparts). */
    readonly subdivision: XmlInvoiceValue | undefined
    readonly countryCode: XmlInvoiceValue | undefined
}

/** Contact (BG-6, BG-9). */
export interface XmlInvoiceContact extends XmlInvoiceLocation {
    readonly name: XmlInvoiceValue | undefined
    readonly telephone: XmlInvoiceValue | undefined
    readonly email: XmlInvoiceValue | undefined
}

/**
 * A party: seller (BG-4), buyer (BG-7), payee (BG-10) or tax
 * representative of the seller (BG-11), as far as the syntax has its fields.
 */
export interface XmlInvoiceParty extends XmlInvoiceLocation {
    readonly name: XmlInvoiceValue | undefined
    /** Party identifiers (BT-29, BT-46, BT-60). */
    readonly ids: readonly XmlInvoiceIdentifier[]
    /** Trading name (BT-28, BT-45). */
    readonly tradingName: XmlInvoiceValue | undefined
    /** Legal registration identifier (BT-30, BT-47, BT-61). */
    readonly legalRegistrationId: XmlInvoiceIdentifier | undefined
    /** VAT identifier (BT-31, BT-48, BT-63). */
    readonly vatId: XmlInvoiceValue | undefined
    /** Tax registration identifier of the seller (BT-32). */
    readonly taxRegistrationId: XmlInvoiceValue | undefined
    /** Additional legal information (BT-33). */
    readonly additionalLegalInformation: XmlInvoiceValue | undefined
    /** Electronic address (BT-34, BT-49). */
    readonly electronicAddress: XmlInvoiceIdentifier | undefined
    readonly address: XmlInvoiceAddress | undefined
    readonly contact: XmlInvoiceContact | undefined
}

/** Invoice note (BG-1). UBL has no subject code. */
export interface XmlInvoiceNote extends XmlInvoiceLocation {
    readonly subjectCode: XmlInvoiceValue | undefined
    readonly content: XmlInvoiceValue | undefined
}

/** Preceding invoice reference (BG-3). */
export interface XmlInvoicePrecedingInvoice extends XmlInvoiceLocation {
    readonly number: XmlInvoiceValue | undefined
    readonly issueDate: XmlInvoiceDate | undefined
}

/** Additional supporting document (BG-24). */
export interface XmlInvoiceSupportingDocument extends XmlInvoiceLocation {
    readonly id: XmlInvoiceValue | undefined
    readonly description: XmlInvoiceValue | undefined
    /** External document location (BT-124). */
    readonly uri: XmlInvoiceValue | undefined
    readonly attachment: XmlInvoiceBinaryObject | undefined
}

/** Invoicing period of the document (BG-14) or of a line (BG-26). */
export interface XmlInvoicePeriod extends XmlInvoiceLocation {
    readonly start: XmlInvoiceDate | undefined
    readonly end: XmlInvoiceDate | undefined
}

/**
 * Delivery information (BG-13) with the deliver-to address
 * (BG-15), absent without any of its values.
 */
export interface XmlInvoiceDelivery extends XmlInvoiceLocation {
    /** Deliver-to party name (BT-70). */
    readonly partyName: XmlInvoiceValue | undefined
    /** Deliver-to location identifier (BT-71). */
    readonly locationId: XmlInvoiceIdentifier | undefined
    /** Actual delivery date (BT-72). */
    readonly date: XmlInvoiceDate | undefined
    readonly address: XmlInvoiceAddress | undefined
}

/** Credit transfer (BG-17). */
export interface XmlInvoiceCreditTransfer {
    /** Payment account identifier, for example an IBAN (BT-84). */
    readonly accountId: XmlInvoiceValue | undefined
    readonly accountName: XmlInvoiceValue | undefined
    /** Payment service provider identifier, for example a BIC (BT-86). */
    readonly providerId: XmlInvoiceValue | undefined
}

/** Payment card information (BG-18). */
export interface XmlInvoicePaymentCard {
    /** Primary account number, usually masked (BT-87). */
    readonly number: XmlInvoiceValue | undefined
    readonly holderName: XmlInvoiceValue | undefined
}

/** Direct debit (BG-19). */
export interface XmlInvoiceDirectDebit {
    readonly mandateReference: XmlInvoiceValue | undefined
    /** Bank assigned creditor identifier (BT-90). */
    readonly creditorId: XmlInvoiceValue | undefined
    readonly debitedAccountId: XmlInvoiceValue | undefined
}

/** One payment means of the XML with its type code (BT-81). */
export interface XmlInvoicePaymentMeans extends XmlInvoiceLocation {
    readonly typeCode: XmlInvoiceValue | undefined
    /** Payment means text (BT-82). */
    readonly information: XmlInvoiceValue | undefined
    readonly creditTransfer: XmlInvoiceCreditTransfer | undefined
    readonly card: XmlInvoicePaymentCard | undefined
}

/** Payment instructions (BG-16). */
export interface XmlInvoicePayment {
    readonly means: readonly XmlInvoicePaymentMeans[]
    /** Remittance information (BT-83). */
    readonly remittanceInformation: XmlInvoiceValue | undefined
    readonly directDebit: XmlInvoiceDirectDebit | undefined
}

/**
 * VAT category of a line, an allowance or charge, or a VAT
 * breakdown, with the tax scheme or type code ('VAT') of the syntax.
 */
export interface XmlInvoiceTax extends XmlInvoiceLocation {
    /** VAT category code, such as 'S' for the standard rate. */
    readonly category: XmlInvoiceValue | undefined
    /** VAT percentage. */
    readonly rate: XmlInvoiceValue | undefined
    /** VAT exemption reason text (BT-120), only in the VAT breakdown. */
    readonly exemptionReason: XmlInvoiceValue | undefined
    /** VAT exemption reason code (BT-121), only in the VAT breakdown. */
    readonly exemptionReasonCode: XmlInvoiceValue | undefined
    readonly scheme: XmlInvoiceValue | undefined
}

/**
 * Allowance or charge of the document (BG-20, BG-21) or of a
 * line (BG-27, BG-28). An indicator other than 'true' or '1' counts as an
 * allowance.
 */
export interface XmlInvoiceAllowanceCharge extends XmlInvoiceLocation {
    readonly chargeIndicator: XmlInvoiceValue | undefined
    readonly amount: XmlInvoiceAmount | undefined
    readonly baseAmount: XmlInvoiceAmount | undefined
    readonly percentage: XmlInvoiceValue | undefined
    readonly reason: XmlInvoiceValue | undefined
    readonly reasonCode: XmlInvoiceValue | undefined
    /** VAT category of a document-level allowance or charge. */
    readonly tax: XmlInvoiceTax | undefined
}

/** VAT breakdown (BG-23). */
export interface XmlInvoiceTaxSubtotal extends XmlInvoiceLocation {
    readonly tax: XmlInvoiceTax | undefined
    readonly taxableAmount: XmlInvoiceAmount | undefined
    readonly taxAmount: XmlInvoiceAmount | undefined
}

/** Document totals (BG-22). */
export interface XmlInvoiceTotals {
    /** Sum of the line net amounts (BT-106). */
    readonly lineNetAmount: XmlInvoiceAmount | undefined
    /** Sum of the allowances of the document (BT-107). */
    readonly allowanceTotal: XmlInvoiceAmount | undefined
    /** Sum of the charges of the document (BT-108). */
    readonly chargeTotal: XmlInvoiceAmount | undefined
    /** Total without VAT (BT-109). */
    readonly taxExclusive: XmlInvoiceAmount | undefined
    /** Total VAT amount (BT-110). */
    readonly taxTotal: XmlInvoiceAmount | undefined
    /** Invoice total VAT amount in the VAT accounting currency (BT-111). */
    readonly taxTotalInTaxCurrency: XmlInvoiceAmount | undefined
    /** Total with VAT (BT-112). */
    readonly taxInclusive: XmlInvoiceAmount | undefined
    /** Paid amount (BT-113). */
    readonly prepaidAmount: XmlInvoiceAmount | undefined
    /** Rounding amount (BT-114). */
    readonly roundingAmount: XmlInvoiceAmount | undefined
    /** Amount due for payment (BT-115). */
    readonly payableAmount: XmlInvoiceAmount | undefined
}

/** Price details of a line (BG-29). */
export interface XmlInvoicePrice {
    readonly netPrice: XmlInvoiceAmount | undefined
    /** Item price discount (BT-147). */
    readonly discount: XmlInvoiceAmount | undefined
    readonly grossPrice: XmlInvoiceAmount | undefined
    readonly baseQuantity: XmlInvoiceQuantity | undefined
}

/** Item attribute (BG-32). */
export interface XmlInvoiceItemAttribute extends XmlInvoiceLocation {
    readonly name: XmlInvoiceValue | undefined
    readonly value: XmlInvoiceValue | undefined
}

/** Item information (BG-31). */
export interface XmlInvoiceItem extends XmlInvoiceLocation {
    readonly name: XmlInvoiceValue | undefined
    readonly description: XmlInvoiceValue | undefined
    readonly sellerId: XmlInvoiceValue | undefined
    readonly buyerId: XmlInvoiceValue | undefined
    readonly standardId: XmlInvoiceIdentifier | undefined
    readonly classifications: readonly XmlInvoiceClassification[]
    readonly originCountry: XmlInvoiceValue | undefined
    readonly attributes: readonly XmlInvoiceItemAttribute[]
}

/** Invoice line (BG-25). */
export interface XmlInvoiceLine extends XmlInvoiceLocation {
    readonly id: XmlInvoiceValue | undefined
    readonly note: XmlInvoiceValue | undefined
    /** Invoice line object identifier (BT-128). */
    readonly objectId: XmlInvoiceIdentifier | undefined
    readonly quantity: XmlInvoiceQuantity | undefined
    readonly netAmount: XmlInvoiceAmount | undefined
    readonly orderLineReference: XmlInvoiceValue | undefined
    readonly buyerAccountingReference: XmlInvoiceValue | undefined
    readonly period: XmlInvoicePeriod | undefined
    readonly allowances: readonly XmlInvoiceAllowanceCharge[]
    readonly charges: readonly XmlInvoiceAllowanceCharge[]
    readonly price: XmlInvoicePrice
    /** Line VAT information (BG-30). */
    readonly tax: XmlInvoiceTax | undefined
    readonly item: XmlInvoiceItem | undefined
}

/**
 * The business data of an electronic invoice as its XML has
 * it, in the groups of EN 16931. Values are not checked against the rules
 * of the profile. A group that one element holds is absent without it;
 * repeated groups are in the order of the XML.
 */
export interface XmlInvoice extends XmlInvoiceLocation {
    readonly syntax: XmlInvoiceSyntax
    /** Undefined for an unknown specification identifier. */
    readonly profile: XmlInvoiceProfile | undefined
    /** Specification identifier (BT-24). */
    readonly specificationId: XmlInvoiceValue | undefined
    /** Business process type (BT-23). */
    readonly businessProcessId: XmlInvoiceValue | undefined
    readonly number: XmlInvoiceValue | undefined
    /** Invoice type code (BT-3), for example '380' for an invoice. */
    readonly typeCode: XmlInvoiceValue | undefined
    readonly issueDate: XmlInvoiceDate | undefined
    /** Payment due date (BT-9). */
    readonly dueDate: XmlInvoiceDate | undefined
    /** Invoice currency code (BT-5). */
    readonly currency: XmlInvoiceValue | undefined
    /** VAT accounting currency code (BT-6). */
    readonly taxCurrency: XmlInvoiceValue | undefined
    /** Value added tax point date (BT-7). */
    readonly taxPointDate: XmlInvoiceDate | undefined
    /** Value added tax point date code (BT-8). */
    readonly taxPointDateCode: XmlInvoiceValue | undefined
    /** Buyer reference (BT-10), in Germany the Leitweg-ID. */
    readonly buyerReference: XmlInvoiceValue | undefined
    readonly projectReference: XmlInvoiceValue | undefined
    readonly contractReference: XmlInvoiceValue | undefined
    readonly purchaseOrderReference: XmlInvoiceValue | undefined
    readonly salesOrderReference: XmlInvoiceValue | undefined
    readonly receivingAdviceReference: XmlInvoiceValue | undefined
    readonly despatchAdviceReference: XmlInvoiceValue | undefined
    readonly tenderOrLotReference: XmlInvoiceValue | undefined
    /** Invoiced object identifier (BT-18). */
    readonly invoicedObjectId: XmlInvoiceIdentifier | undefined
    /** Buyer accounting reference (BT-19). */
    readonly buyerAccountingReference: XmlInvoiceValue | undefined
    /** Payment terms (BT-20). */
    readonly paymentTerms: XmlInvoiceValue | undefined
    readonly notes: readonly XmlInvoiceNote[]
    readonly precedingInvoices: readonly XmlInvoicePrecedingInvoice[]
    readonly seller: XmlInvoiceParty | undefined
    readonly buyer: XmlInvoiceParty | undefined
    readonly payee: XmlInvoiceParty | undefined
    readonly taxRepresentative: XmlInvoiceParty | undefined
    readonly delivery: XmlInvoiceDelivery | undefined
    readonly invoicingPeriod: XmlInvoicePeriod | undefined
    readonly payment: XmlInvoicePayment
    readonly allowances: readonly XmlInvoiceAllowanceCharge[]
    readonly charges: readonly XmlInvoiceAllowanceCharge[]
    readonly totals: XmlInvoiceTotals
    readonly taxBreakdown: readonly XmlInvoiceTaxSubtotal[]
    readonly supportingDocuments: readonly XmlInvoiceSupportingDocument[]
    readonly lines: readonly XmlInvoiceLine[]
}

/**
 * The result of `readXmlInvoice()`. The three statuses stay in 1.x; a minor
 * release can add a `reason`.
 */
export type XmlInvoiceReading =
    | { readonly status: 'ready'; readonly invoice: XmlInvoice }
    /** XML of another kind or version, for example ZUGFeRD 1.0 or Order-X. */
    | { readonly status: 'unsupported' }
    /** No well-formed XML that the reader accepts. */
    | {
          readonly status: 'unreadable'
          /**
           * An encoding that the reader does not support or bytes invalid
           * in it, a document type declaration, a limit, or the markup.
           */
          readonly reason: 'encoding' | 'doctype' | 'limit' | 'syntax'
          readonly message: string
          readonly line?: number
          readonly column?: number
          /**
           * With reason `encoding`: the label of an encoding that the reader
           * does not support, as the XML declares it, such as `Shift_JIS`.
           * Absent for bytes that are invalid in a supported encoding.
           */
          readonly encoding?: string
      }
