// UBL 2.1 invoices and credit notes in the groups of EN 16931, following
// its UBL binding (EN 16931-3-2).
import type {
    XmlInvoice,
    XmlInvoiceAddress,
    XmlInvoiceAllowanceCharge,
    XmlInvoiceContact,
    XmlInvoiceDelivery,
    XmlInvoiceItem,
    XmlInvoiceItemAttribute,
    XmlInvoiceLine,
    XmlInvoiceNote,
    XmlInvoiceParty,
    XmlInvoicePayment,
    XmlInvoicePaymentMeans,
    XmlInvoicePeriod,
    XmlInvoicePrecedingInvoice,
    XmlInvoiceSupportingDocument,
    XmlInvoiceTax,
    XmlInvoiceTaxSubtotal,
    XmlInvoiceValue,
} from './Types/xml-invoice.ts'
import type { XmlElement } from './Types/xml-reader.ts'
import {
    amountOf,
    attributeOf,
    binaryObjectOf,
    classificationOf,
    dateOf,
    elementQueries,
    hasAny,
    identifierOf,
    locationOf,
    profileOf,
    quantityOf,
    splitCharges,
    valueOf,
} from './xml-values.ts'

export const ublNamespaces = {
    invoice: 'urn:oasis:names:specification:ubl:schema:xsd:Invoice-2',
    creditNote: 'urn:oasis:names:specification:ubl:schema:xsd:CreditNote-2',
} as const

const { first, all, firstIn } = elementQueries({
    cac: 'urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2',
    cbc: 'urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2',
})

const text = (
    parent: XmlElement | undefined,
    ...names: readonly string[]
): XmlInvoiceValue | undefined => valueOf(first(parent, ...names))

/** The identifier of a bank assigned creditor (BT-90), not of a party. */
const isCreditorId = (id: XmlElement): boolean =>
    attributeOf(id, 'schemeID')?.value === 'SEPA'

const partyIds = (element: XmlElement | undefined): readonly XmlElement[] =>
    all(element, 'cac:PartyIdentification').flatMap((identification) =>
        all(identification, 'cbc:ID'),
    )

const typeCodeOf = (document: XmlElement): string | undefined =>
    text(document, 'cbc:DocumentTypeCode')?.value

const address = (
    element: XmlElement | undefined,
): XmlInvoiceAddress | undefined =>
    element && {
        line1: text(element, 'cbc:StreetName'),
        line2: text(element, 'cbc:AdditionalStreetName'),
        line3: text(element, 'cac:AddressLine', 'cbc:Line'),
        city: text(element, 'cbc:CityName'),
        postalCode: text(element, 'cbc:PostalZone'),
        countryCode: text(element, 'cac:Country', 'cbc:IdentificationCode'),
        subdivision: text(element, 'cbc:CountrySubentity'),
        ...locationOf(element),
    }

const contact = (
    element: XmlElement | undefined,
): XmlInvoiceContact | undefined =>
    element && {
        name: text(element, 'cbc:Name'),
        telephone: text(element, 'cbc:Telephone'),
        email: text(element, 'cbc:ElectronicMail'),
        ...locationOf(element),
    }

/**
 * A party of the group `element`, whose fields are in `party`. The seller
 * and the buyer have a legal name; the payee and the tax representative
 * have a party name in its place.
 */
function party(
    element: XmlElement | undefined,
    fields: XmlElement | undefined,
    legalName: boolean,
): XmlInvoiceParty | undefined {
    if (element === undefined) return undefined
    const legal = first(fields, 'cac:PartyLegalEntity')
    const schemes = all(fields, 'cac:PartyTaxScheme')
    const vat = schemes.find(
        (scheme) => text(scheme, 'cac:TaxScheme', 'cbc:ID')?.value === 'VAT',
    )
    const partyName = text(fields, 'cac:PartyName', 'cbc:Name')
    return {
        name: legalName ? text(legal, 'cbc:RegistrationName') : partyName,
        vatId: text(vat, 'cbc:CompanyID'),
        taxRegistrationId: text(
            schemes.find((scheme) => scheme !== vat),
            'cbc:CompanyID',
        ),
        ids: partyIds(fields)
            .filter((id) => !isCreditorId(id))
            .flatMap((id) => identifierOf(id) ?? []),
        tradingName: legalName ? partyName : undefined,
        legalRegistrationId: identifierOf(first(legal, 'cbc:CompanyID')),
        additionalLegalInformation: text(legal, 'cbc:CompanyLegalForm'),
        electronicAddress: identifierOf(first(fields, 'cbc:EndpointID')),
        address: address(first(fields, 'cac:PostalAddress')),
        contact: contact(first(fields, 'cac:Contact')),
        ...locationOf(element),
    }
}

const tax = (element: XmlElement | undefined): XmlInvoiceTax | undefined =>
    element && {
        category: text(element, 'cbc:ID'),
        rate: text(element, 'cbc:Percent'),
        exemptionReason: text(element, 'cbc:TaxExemptionReason'),
        exemptionReasonCode: text(element, 'cbc:TaxExemptionReasonCode'),
        scheme: text(element, 'cac:TaxScheme', 'cbc:ID'),
        ...locationOf(element),
    }

const allowanceCharge = (element: XmlElement): XmlInvoiceAllowanceCharge => ({
    chargeIndicator: text(element, 'cbc:ChargeIndicator'),
    amount: amountOf(first(element, 'cbc:Amount')),
    baseAmount: amountOf(first(element, 'cbc:BaseAmount')),
    percentage: text(element, 'cbc:MultiplierFactorNumeric'),
    reason: text(element, 'cbc:AllowanceChargeReason'),
    reasonCode: text(element, 'cbc:AllowanceChargeReasonCode'),
    tax: tax(first(element, 'cac:TaxCategory')),
    ...locationOf(element),
})

const period = (
    element: XmlElement | undefined,
): XmlInvoicePeriod | undefined =>
    element && {
        start: dateOf(first(element, 'cbc:StartDate')),
        end: dateOf(first(element, 'cbc:EndDate')),
        ...locationOf(element),
    }

const delivery = (
    element: XmlElement | undefined,
): XmlInvoiceDelivery | undefined =>
    element && {
        partyName: text(
            element,
            'cac:DeliveryParty',
            'cac:PartyName',
            'cbc:Name',
        ),
        locationId: identifierOf(
            first(element, 'cac:DeliveryLocation', 'cbc:ID'),
        ),
        date: dateOf(first(element, 'cbc:ActualDeliveryDate')),
        address: address(first(element, 'cac:DeliveryLocation', 'cac:Address')),
        ...locationOf(element),
    }

function paymentMeans(element: XmlElement): XmlInvoicePaymentMeans {
    const code = first(element, 'cbc:PaymentMeansCode')
    const account = first(element, 'cac:PayeeFinancialAccount')
    const card = first(element, 'cac:CardAccount')
    const creditTransfer = {
        accountId: text(account, 'cbc:ID'),
        accountName: text(account, 'cbc:Name'),
        providerId: text(account, 'cac:FinancialInstitutionBranch', 'cbc:ID'),
    }
    const cardDetails = {
        number: text(card, 'cbc:PrimaryAccountNumberID'),
        holderName: text(card, 'cbc:HolderName'),
    }
    return {
        typeCode: valueOf(code),
        information: attributeOf(code, 'name'),
        creditTransfer: hasAny(creditTransfer) ? creditTransfer : undefined,
        card: hasAny(cardDetails) ? cardDetails : undefined,
        ...locationOf(element),
    }
}

function payment(root: XmlElement): XmlInvoicePayment {
    const means = all(root, 'cac:PaymentMeans')
    const creditorId = [
        ...partyIds(first(root, 'cac:AccountingSupplierParty', 'cac:Party')),
        ...partyIds(first(root, 'cac:PayeeParty')),
    ].find(isCreditorId)
    const directDebit = {
        mandateReference: valueOf(
            firstIn(means, 'cac:PaymentMandate', 'cbc:ID'),
        ),
        creditorId: valueOf(creditorId),
        debitedAccountId: valueOf(
            firstIn(
                means,
                'cac:PaymentMandate',
                'cac:PayerFinancialAccount',
                'cbc:ID',
            ),
        ),
    }
    return {
        means: means.map(paymentMeans),
        remittanceInformation: valueOf(firstIn(means, 'cbc:PaymentID')),
        directDebit: hasAny(directDebit) ? directDebit : undefined,
    }
}

const itemAttribute = (element: XmlElement): XmlInvoiceItemAttribute => ({
    name: text(element, 'cbc:Name'),
    value: text(element, 'cbc:Value'),
    ...locationOf(element),
})

function item(element: XmlElement | undefined): XmlInvoiceItem | undefined {
    if (element === undefined) return undefined
    return {
        name: text(element, 'cbc:Name'),
        description: text(element, 'cbc:Description'),
        sellerId: text(element, 'cac:SellersItemIdentification', 'cbc:ID'),
        buyerId: text(element, 'cac:BuyersItemIdentification', 'cbc:ID'),
        standardId: identifierOf(
            first(element, 'cac:StandardItemIdentification', 'cbc:ID'),
        ),
        classifications: all(element, 'cac:CommodityClassification').flatMap(
            (classification) =>
                classificationOf(
                    first(classification, 'cbc:ItemClassificationCode'),
                ) ?? [],
        ),
        originCountry: text(
            element,
            'cac:OriginCountry',
            'cbc:IdentificationCode',
        ),
        attributes: all(element, 'cac:AdditionalItemProperty').map(
            itemAttribute,
        ),
        ...locationOf(element),
    }
}

function line(element: XmlElement, creditNote: boolean): XmlInvoiceLine {
    const product = first(element, 'cac:Item')
    const price = first(element, 'cac:Price')
    const priceDiscount = first(price, 'cac:AllowanceCharge')
    const object = all(element, 'cac:DocumentReference').find(
        (document) => typeCodeOf(document) === '130',
    )
    return {
        id: text(element, 'cbc:ID'),
        note: text(element, 'cbc:Note'),
        objectId: identifierOf(first(object, 'cbc:ID')),
        quantity: quantityOf(
            first(
                element,
                creditNote ? 'cbc:CreditedQuantity' : 'cbc:InvoicedQuantity',
            ),
        ),
        netAmount: amountOf(first(element, 'cbc:LineExtensionAmount')),
        orderLineReference: text(
            element,
            'cac:OrderLineReference',
            'cbc:LineID',
        ),
        buyerAccountingReference: text(element, 'cbc:AccountingCost'),
        period: period(first(element, 'cac:InvoicePeriod')),
        ...splitCharges(
            all(element, 'cac:AllowanceCharge').map(allowanceCharge),
        ),
        price: {
            netPrice: amountOf(first(price, 'cbc:PriceAmount')),
            discount: amountOf(first(priceDiscount, 'cbc:Amount')),
            grossPrice: amountOf(first(priceDiscount, 'cbc:BaseAmount')),
            baseQuantity: quantityOf(first(price, 'cbc:BaseQuantity')),
        },
        tax: tax(first(product, 'cac:ClassifiedTaxCategory')),
        item: item(product),
        ...locationOf(element),
    }
}

/** A note (BT-22); UBL has no subject code (BT-21) of its own. */
const note = (element: XmlElement): XmlInvoiceNote => ({
    subjectCode: undefined,
    content: valueOf(element),
    ...locationOf(element),
})

const precedingInvoice = (element: XmlElement): XmlInvoicePrecedingInvoice => ({
    number: text(element, 'cac:InvoiceDocumentReference', 'cbc:ID'),
    issueDate: dateOf(
        first(element, 'cac:InvoiceDocumentReference', 'cbc:IssueDate'),
    ),
    ...locationOf(element),
})

const taxSubtotal = (element: XmlElement): XmlInvoiceTaxSubtotal => ({
    tax: tax(first(element, 'cac:TaxCategory')),
    taxableAmount: amountOf(first(element, 'cbc:TaxableAmount')),
    taxAmount: amountOf(first(element, 'cbc:TaxAmount')),
    ...locationOf(element),
})

const supportingDocument = (
    element: XmlElement,
): XmlInvoiceSupportingDocument => ({
    id: text(element, 'cbc:ID'),
    description: text(element, 'cbc:DocumentDescription'),
    uri: text(element, 'cac:Attachment', 'cac:ExternalReference', 'cbc:URI'),
    attachment: binaryObjectOf(
        first(element, 'cac:Attachment', 'cbc:EmbeddedDocumentBinaryObject'),
    ),
    ...locationOf(element),
})

/** The invoice or credit note in a UBL root element. */
export function readUbl(
    root: XmlElement,
    syntax: 'ubl-invoice' | 'ubl-credit-note',
): XmlInvoice {
    const creditNote = syntax === 'ubl-credit-note'
    const specificationId = text(root, 'cbc:CustomizationID')
    const currency = text(root, 'cbc:DocumentCurrencyCode')
    const documents = all(root, 'cac:AdditionalDocumentReference')
    // A credit note has no ProjectReference but a document of type 50.
    const projectDocument = creditNote
        ? documents.find((document) => typeCodeOf(document) === '50')
        : undefined
    // A second total can repeat the VAT in the currency of the tax office.
    const taxTotals = all(root, 'cac:TaxTotal')
    const taxTotal =
        taxTotals.find(
            (total) =>
                attributeOf(first(total, 'cbc:TaxAmount'), 'currencyID')
                    ?.value === currency?.value,
        ) ?? taxTotals[0]
    const monetary = first(root, 'cac:LegalMonetaryTotal')
    const amount = (name: string) => amountOf(first(monetary, name))
    const supplier = first(root, 'cac:AccountingSupplierParty')
    const customer = first(root, 'cac:AccountingCustomerParty')
    const payee = first(root, 'cac:PayeeParty')
    const representative = first(root, 'cac:TaxRepresentativeParty')
    return {
        syntax,
        profile: profileOf(specificationId),
        specificationId,
        businessProcessId: text(root, 'cbc:ProfileID'),
        number: text(root, 'cbc:ID'),
        typeCode: text(
            root,
            creditNote ? 'cbc:CreditNoteTypeCode' : 'cbc:InvoiceTypeCode',
        ),
        issueDate: dateOf(first(root, 'cbc:IssueDate')),
        // A credit note has its due date in the payment means.
        dueDate: dateOf(
            first(root, 'cbc:DueDate') ??
                firstIn(all(root, 'cac:PaymentMeans'), 'cbc:PaymentDueDate'),
        ),
        currency,
        taxCurrency: text(root, 'cbc:TaxCurrencyCode'),
        taxPointDate: dateOf(first(root, 'cbc:TaxPointDate')),
        taxPointDateCode: text(
            root,
            'cac:InvoicePeriod',
            'cbc:DescriptionCode',
        ),
        buyerReference: text(root, 'cbc:BuyerReference'),
        projectReference:
            text(root, 'cac:ProjectReference', 'cbc:ID') ??
            text(projectDocument, 'cbc:ID'),
        contractReference: text(
            root,
            'cac:ContractDocumentReference',
            'cbc:ID',
        ),
        purchaseOrderReference: text(root, 'cac:OrderReference', 'cbc:ID'),
        salesOrderReference: text(
            root,
            'cac:OrderReference',
            'cbc:SalesOrderID',
        ),
        receivingAdviceReference: text(
            root,
            'cac:ReceiptDocumentReference',
            'cbc:ID',
        ),
        despatchAdviceReference: text(
            root,
            'cac:DespatchDocumentReference',
            'cbc:ID',
        ),
        tenderOrLotReference: text(
            root,
            'cac:OriginatorDocumentReference',
            'cbc:ID',
        ),
        invoicedObjectId: identifierOf(
            first(
                documents.find((document) => typeCodeOf(document) === '130'),
                'cbc:ID',
            ),
        ),
        buyerAccountingReference: text(root, 'cbc:AccountingCost'),
        paymentTerms: text(root, 'cac:PaymentTerms', 'cbc:Note'),
        notes: all(root, 'cbc:Note').map(note),
        precedingInvoices: all(root, 'cac:BillingReference').map(
            precedingInvoice,
        ),
        seller: party(supplier, first(supplier, 'cac:Party'), true),
        buyer: party(customer, first(customer, 'cac:Party'), true),
        payee: party(payee, payee, false),
        taxRepresentative: party(representative, representative, false),
        delivery: delivery(first(root, 'cac:Delivery')),
        invoicingPeriod: period(first(root, 'cac:InvoicePeriod')),
        payment: payment(root),
        ...splitCharges(all(root, 'cac:AllowanceCharge').map(allowanceCharge)),
        totals: {
            lineNetAmount: amount('cbc:LineExtensionAmount'),
            allowanceTotal: amount('cbc:AllowanceTotalAmount'),
            chargeTotal: amount('cbc:ChargeTotalAmount'),
            taxExclusive: amount('cbc:TaxExclusiveAmount'),
            taxTotal: amountOf(first(taxTotal, 'cbc:TaxAmount')),
            taxTotalInTaxCurrency: amountOf(
                first(
                    taxTotals.find((total) => total !== taxTotal),
                    'cbc:TaxAmount',
                ),
            ),
            taxInclusive: amount('cbc:TaxInclusiveAmount'),
            prepaidAmount: amount('cbc:PrepaidAmount'),
            roundingAmount: amount('cbc:PayableRoundingAmount'),
            payableAmount: amount('cbc:PayableAmount'),
        },
        taxBreakdown: all(taxTotal, 'cac:TaxSubtotal').map(taxSubtotal),
        supportingDocuments: documents
            .filter(
                (document) =>
                    document !== projectDocument &&
                    typeCodeOf(document) !== '130',
            )
            .map(supportingDocument),
        lines: all(
            root,
            creditNote ? 'cac:CreditNoteLine' : 'cac:InvoiceLine',
        ).map((element) => line(element, creditNote)),
        ...locationOf(root),
    }
}
