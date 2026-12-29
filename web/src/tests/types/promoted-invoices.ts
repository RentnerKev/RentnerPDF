// Compile-time checks for the functions for received invoices, stable since
// v1.5.0 (tsconfig.type-tests.json). The types below are copies of what was
// promised. New options, fields, profiles, reasons and codes may be added in
// 1.x; a change that no longer fits a copy breaks applications.
import {
    createXmlInvoiceReport,
    readXmlInvoice,
    renderXmlInvoice,
    validateXmlInvoice,
    type XmlInvoice,
    type XmlInvoiceFinding,
    type XmlInvoiceProfile,
    type XmlInvoiceReading,
    type XmlInvoiceReadOptions,
    type XmlInvoiceRenderOptions,
    type XmlInvoiceReport,
    type XmlInvoiceUnchecked,
    type XmlInvoiceValidation,
} from '../../index.ts'

type Xml = string | Uint8Array | ArrayBuffer
type Syntax = 'cii' | 'ubl-invoice' | 'ubl-credit-note'
type Profile =
    'MINIMUM' | 'BASIC WL' | 'BASIC' | 'EN 16931' | 'EXTENDED' | 'XRECHNUNG'

interface PromisedReadOptions {
    readonly limits?: {
        readonly maxInputBytes?: number
        readonly maxDepth?: number
        readonly maxElements?: number
        readonly maxAttributes?: number
    }
    readonly assetBaseUrl?: string | URL
}
interface PromisedRenderOptions extends PromisedReadOptions {
    readonly fileName: string
    readonly locale?: 'en' | 'de'
    readonly signal?: AbortSignal
}

interface Location {
    readonly line: number
    readonly column: number
    readonly path: string
}
interface Value extends Location {
    readonly value: string
    readonly text: string
}
/** Fields that can be absent in the XML. */
type Fields<Name extends string, Type = Value> = {
    readonly [Key in Name]: Type | undefined
}
type Money = Value & Fields<'currency'>
type Quantity = Value & Fields<'unitCode'>
type Identifier = Value & Fields<'scheme'>
type DateValue = Value & Fields<'format'>
type Period = Location & Fields<'start' | 'end', DateValue>
type Address = Location &
    Fields<
        | 'line1'
        | 'line2'
        | 'line3'
        | 'city'
        | 'postalCode'
        | 'subdivision'
        | 'countryCode'
    >
type Contact = Location & Fields<'name' | 'telephone' | 'email'>
type Party = Location &
    Fields<
        | 'name'
        | 'tradingName'
        | 'vatId'
        | 'taxRegistrationId'
        | 'additionalLegalInformation'
    > &
    Fields<'legalRegistrationId' | 'electronicAddress', Identifier> &
    Fields<'address', Address> &
    Fields<'contact', Contact> & { readonly ids: readonly Identifier[] }
type Tax = Location &
    Fields<
        | 'category'
        | 'rate'
        | 'exemptionReason'
        | 'exemptionReasonCode'
        | 'scheme'
    >
type AllowanceCharge = Location &
    Fields<'chargeIndicator' | 'percentage' | 'reason' | 'reasonCode'> &
    Fields<'amount' | 'baseAmount', Money> &
    Fields<'tax', Tax>
type Item = Location &
    Fields<'name' | 'description' | 'sellerId' | 'buyerId' | 'originCountry'> &
    Fields<'standardId', Identifier> & {
        readonly classifications: readonly (Identifier &
            Fields<'schemeVersion'>)[]
        readonly attributes: readonly (Location & Fields<'name' | 'value'>)[]
    }
type Line = Location &
    Fields<'id' | 'note' | 'orderLineReference' | 'buyerAccountingReference'> &
    Fields<'objectId', Identifier> &
    Fields<'quantity', Quantity> &
    Fields<'netAmount', Money> &
    Fields<'period', Period> &
    Fields<'tax', Tax> &
    Fields<'item', Item> & {
        readonly allowances: readonly AllowanceCharge[]
        readonly charges: readonly AllowanceCharge[]
        readonly price: Fields<'netPrice' | 'discount' | 'grossPrice', Money> &
            Fields<'baseQuantity', Quantity>
    }
type Payment = Fields<'remittanceInformation'> &
    Fields<
        'directDebit',
        Fields<'mandateReference' | 'creditorId' | 'debitedAccountId'>
    > & {
        readonly means: readonly (Location &
            Fields<'typeCode' | 'information'> &
            Fields<
                'creditTransfer',
                Fields<'accountId' | 'accountName' | 'providerId'>
            > &
            Fields<'card', Fields<'number' | 'holderName'>>)[]
    }
type Totals = Fields<
    | 'lineNetAmount'
    | 'allowanceTotal'
    | 'chargeTotal'
    | 'taxExclusive'
    | 'taxTotal'
    | 'taxTotalInTaxCurrency'
    | 'taxInclusive'
    | 'prepaidAmount'
    | 'roundingAmount'
    | 'payableAmount',
    Money
>
type PromisedInvoice = Location &
    Fields<
        | 'specificationId'
        | 'businessProcessId'
        | 'number'
        | 'typeCode'
        | 'currency'
        | 'taxCurrency'
        | 'taxPointDateCode'
        | 'buyerReference'
        | 'projectReference'
        | 'contractReference'
        | 'purchaseOrderReference'
        | 'salesOrderReference'
        | 'receivingAdviceReference'
        | 'despatchAdviceReference'
        | 'tenderOrLotReference'
        | 'buyerAccountingReference'
        | 'paymentTerms'
    > &
    Fields<'issueDate' | 'dueDate' | 'taxPointDate', DateValue> &
    Fields<'invoicedObjectId', Identifier> &
    Fields<'seller' | 'buyer' | 'payee' | 'taxRepresentative', Party> &
    Fields<
        'delivery',
        Location &
            Fields<'partyName'> &
            Fields<'locationId', Identifier> &
            Fields<'date', DateValue> &
            Fields<'address', Address>
    > &
    Fields<'invoicingPeriod', Period> & {
        readonly syntax: Syntax
        readonly profile: string | undefined
        readonly notes: readonly (Location &
            Fields<'subjectCode' | 'content'>)[]
        readonly precedingInvoices: readonly (Location &
            Fields<'number'> &
            Fields<'issueDate', DateValue>)[]
        readonly payment: Payment
        readonly allowances: readonly AllowanceCharge[]
        readonly charges: readonly AllowanceCharge[]
        readonly totals: Totals
        readonly taxBreakdown: readonly (Location &
            Fields<'tax', Tax> &
            Fields<'taxableAmount' | 'taxAmount', Money>)[]
        readonly supportingDocuments: readonly (Location &
            Fields<'id' | 'description' | 'uri'> &
            Fields<'attachment', Value & Fields<'mimeCode' | 'filename'>>)[]
        readonly lines: readonly Line[]
    }

interface PromisedFinding extends Location {
    readonly rule: string
    readonly severity: 'error' | 'warning'
    readonly fields: readonly string[]
    readonly message: string
}
interface PromisedUnchecked {
    readonly code: string
    readonly message: string
}
type Refused =
    | { readonly status: 'unsupported' }
    | {
          readonly status: 'unreadable'
          readonly reason: string
          readonly message: string
          readonly line?: number
          readonly column?: number
          readonly encoding?: string
      }
type PromisedReading =
    { readonly status: 'ready'; readonly invoice: PromisedInvoice } | Refused
type PromisedValidation =
    | {
          readonly status: 'valid' | 'invalid'
          readonly syntax: Syntax
          readonly profile: string | undefined
          readonly specificationId: string | undefined
          readonly rules: string
          readonly findings: readonly PromisedFinding[]
          readonly unchecked: readonly PromisedUnchecked[]
          readonly truncated: boolean
      }
    | {
          readonly status: 'not-validatable'
          readonly syntax: Syntax
          readonly profile: string
          readonly specificationId: string
          readonly message: string
      }
    | Refused
interface PromisedReport {
    readonly format: 'rentnerpdf-invoice-validation'
    readonly formatVersion: 1
    readonly generator: { readonly name: string; readonly version: string }
    readonly file: {
        readonly name: string | null
        readonly size: number
        readonly sha256: string
    }
    readonly status: PromisedValidation['status']
    readonly message: string | null
    readonly syntax: Syntax | null
    readonly profile: string | null
    readonly specificationId: string | null
    readonly rules: {
        readonly checked: readonly string[]
        readonly reference: string
    }
    readonly errors: number
    readonly warnings: number
    readonly truncated: boolean
    readonly unchecked: readonly PromisedUnchecked[]
    readonly findings: readonly PromisedFinding[]
    readonly note: string
}

readXmlInvoice satisfies (
    xml: Xml,
    options?: PromisedReadOptions,
) => Promise<PromisedReading>
validateXmlInvoice satisfies (
    xml: Xml,
    options?: PromisedReadOptions,
) => Promise<PromisedValidation>
renderXmlInvoice satisfies (
    xml: Xml,
    options: PromisedRenderOptions,
) => Promise<Uint8Array<ArrayBuffer>>
createXmlInvoiceReport satisfies (
    validation: XmlInvoiceValidation,
    xml: Xml,
    options?: { readonly fileName?: string },
) => Promise<PromisedReport>

// The exported types under their names.
declare const read: PromisedReadOptions
read satisfies XmlInvoiceReadOptions
declare const render: PromisedRenderOptions
render satisfies XmlInvoiceRenderOptions
declare const invoice: XmlInvoice
invoice satisfies PromisedInvoice
declare const finding: XmlInvoiceFinding
finding satisfies PromisedFinding
declare const unchecked: XmlInvoiceUnchecked
unchecked satisfies PromisedUnchecked
declare const report: XmlInvoiceReport
report satisfies PromisedReport

// The profiles and reasons of v1.5.0 stay; others may be added.
export const profiles = {
    MINIMUM: true,
    'BASIC WL': true,
    BASIC: true,
    'EN 16931': true,
    EXTENDED: true,
    XRECHNUNG: true,
} as const satisfies Partial<Record<XmlInvoiceProfile, true>> &
    Record<Profile, true>
type Reason = Extract<XmlInvoiceReading, { status: 'unreadable' }>['reason']
export const reasons = [
    'encoding',
    'doctype',
    'limit',
    'syntax',
] as const satisfies readonly Reason[]

// Every status has its branch, so none may be added.
export function described(result: XmlInvoiceValidation): string {
    switch (result.status) {
        case 'valid':
        case 'invalid':
            return result.rules.startsWith('XRechnung')
                ? `${result.findings.length} findings in an XRechnung`
                : `${result.findings.length} findings`
        case 'not-validatable':
        case 'unreadable':
            return result.message
        case 'unsupported':
            return 'no invoice'
    }
}

// Newer rules get another version, so the type names no current one only.
declare const rules: Extract<XmlInvoiceValidation, { rules: string }>['rules']
export const isNewer = rules === 'XRechnung 4.0.0'
// @ts-expect-error: no set of rules has this name
export const isUnknown = rules === 'Peppol'
