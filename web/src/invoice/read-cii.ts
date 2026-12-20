// The Cross Industry Invoice of Factur-X, ZUGFeRD 2.x and XRechnung (CII)
// in the groups of EN 16931, following its CII binding (EN 16931-3-3).
import type {
    XmlInvoice,
    XmlInvoiceAddress,
    XmlInvoiceAllowanceCharge,
    XmlInvoiceContact,
    XmlInvoiceDate,
    XmlInvoiceDelivery,
    XmlInvoiceIdentifier,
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
    XmlInvoiceTotals,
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

export const ciiNamespace =
    'urn:un:unece:uncefact:data:standard:CrossIndustryInvoice:100'

const { first, all, firstIn } = elementQueries({
    rsm: ciiNamespace,
    ram: 'urn:un:unece:uncefact:data:standard:ReusableAggregateBusinessInformationEntity:100',
    udt: 'urn:un:unece:uncefact:data:standard:UnqualifiedDataType:100',
    qdt: 'urn:un:unece:uncefact:data:standard:QualifiedDataType:100',
})

const text = (
    parent: XmlElement | undefined,
    ...names: readonly string[]
): XmlInvoiceValue | undefined => valueOf(first(parent, ...names))

/** The date in a container such as `ram:IssueDateTime`. */
const date = (container: XmlElement | undefined): XmlInvoiceDate | undefined =>
    dateOf(
        first(container, 'udt:DateTimeString') ??
            first(container, 'qdt:DateTimeString') ??
            first(container, 'udt:DateString'),
    )

/** A referenced document's identifier, with its reference type as scheme. */
function documentIdOf(
    document: XmlElement | undefined,
): XmlInvoiceIdentifier | undefined {
    const id = text(document, 'ram:IssuerAssignedID')
    return id && { ...id, scheme: text(document, 'ram:ReferenceTypeCode') }
}

const documentsOfType = (
    documents: readonly XmlElement[],
    typeCode: string,
): readonly XmlElement[] =>
    documents.filter(
        (document) => text(document, 'ram:TypeCode')?.value === typeCode,
    )

const address = (
    element: XmlElement | undefined,
): XmlInvoiceAddress | undefined =>
    element && {
        line1: text(element, 'ram:LineOne'),
        line2: text(element, 'ram:LineTwo'),
        line3: text(element, 'ram:LineThree'),
        city: text(element, 'ram:CityName'),
        postalCode: text(element, 'ram:PostcodeCode'),
        countryCode: text(element, 'ram:CountryID'),
        subdivision: text(element, 'ram:CountrySubDivisionName'),
        ...locationOf(element),
    }

const contact = (
    element: XmlElement | undefined,
): XmlInvoiceContact | undefined =>
    element && {
        name:
            text(element, 'ram:PersonName') ??
            text(element, 'ram:DepartmentName'),
        telephone: text(
            element,
            'ram:TelephoneUniversalCommunication',
            'ram:CompleteNumber',
        ),
        email: text(element, 'ram:EmailURIUniversalCommunication', 'ram:URIID'),
        ...locationOf(element),
    }

function party(element: XmlElement | undefined): XmlInvoiceParty | undefined {
    if (element === undefined) return undefined
    const legal = first(element, 'ram:SpecifiedLegalOrganization')
    const registrations = all(element, 'ram:SpecifiedTaxRegistration').map(
        (registration) => first(registration, 'ram:ID'),
    )
    const registration = (scheme: string) =>
        valueOf(
            registrations.find(
                (id) => attributeOf(id, 'schemeID')?.value === scheme,
            ),
        )
    return {
        name: text(element, 'ram:Name'),
        vatId: registration('VA'),
        taxRegistrationId: registration('FC'),
        ids: [
            ...all(element, 'ram:ID'),
            ...all(element, 'ram:GlobalID'),
        ].flatMap((id) => identifierOf(id) ?? []),
        tradingName: text(legal, 'ram:TradingBusinessName'),
        legalRegistrationId: identifierOf(first(legal, 'ram:ID')),
        additionalLegalInformation: text(element, 'ram:Description'),
        electronicAddress: identifierOf(
            first(element, 'ram:URIUniversalCommunication', 'ram:URIID'),
        ),
        address: address(first(element, 'ram:PostalTradeAddress')),
        contact: contact(first(element, 'ram:DefinedTradeContact')),
        ...locationOf(element),
    }
}

const tax = (element: XmlElement | undefined): XmlInvoiceTax | undefined =>
    element && {
        category: text(element, 'ram:CategoryCode'),
        rate: text(element, 'ram:RateApplicablePercent'),
        exemptionReason: text(element, 'ram:ExemptionReason'),
        exemptionReasonCode: text(element, 'ram:ExemptionReasonCode'),
        scheme: text(element, 'ram:TypeCode'),
        ...locationOf(element),
    }

const allowanceCharge = (element: XmlElement): XmlInvoiceAllowanceCharge => ({
    chargeIndicator: text(element, 'ram:ChargeIndicator', 'udt:Indicator'),
    amount: amountOf(first(element, 'ram:ActualAmount')),
    baseAmount: amountOf(first(element, 'ram:BasisAmount')),
    percentage: text(element, 'ram:CalculationPercent'),
    reason: text(element, 'ram:Reason'),
    reasonCode: text(element, 'ram:ReasonCode'),
    tax: tax(first(element, 'ram:CategoryTradeTax')),
    ...locationOf(element),
})

const period = (
    element: XmlElement | undefined,
): XmlInvoicePeriod | undefined =>
    element && {
        start: date(first(element, 'ram:StartDateTime')),
        end: date(first(element, 'ram:EndDateTime')),
        ...locationOf(element),
    }

/** Delivery information, absent without values: CII always has the element. */
function delivery(
    element: XmlElement | undefined,
): XmlInvoiceDelivery | undefined {
    if (element === undefined) return undefined
    const shipTo = first(element, 'ram:ShipToTradeParty')
    const values = {
        partyName: text(shipTo, 'ram:Name'),
        locationId: identifierOf(
            first(shipTo, 'ram:ID') ?? first(shipTo, 'ram:GlobalID'),
        ),
        date: date(
            first(
                element,
                'ram:ActualDeliverySupplyChainEvent',
                'ram:OccurrenceDateTime',
            ),
        ),
        address: address(first(shipTo, 'ram:PostalTradeAddress')),
    }
    return hasAny(values) ? { ...values, ...locationOf(element) } : undefined
}

function paymentMeans(element: XmlElement): XmlInvoicePaymentMeans {
    const account = first(element, 'ram:PayeePartyCreditorFinancialAccount')
    const card = first(element, 'ram:ApplicableTradeSettlementFinancialCard')
    const creditTransfer = {
        accountId:
            text(account, 'ram:IBANID') ?? text(account, 'ram:ProprietaryID'),
        accountName: text(account, 'ram:AccountName'),
        providerId: text(
            element,
            'ram:PayeeSpecifiedCreditorFinancialInstitution',
            'ram:BICID',
        ),
    }
    const cardDetails = {
        number: text(card, 'ram:ID'),
        holderName: text(card, 'ram:CardholderName'),
    }
    return {
        typeCode: text(element, 'ram:TypeCode'),
        information: text(element, 'ram:Information'),
        creditTransfer: hasAny(creditTransfer) ? creditTransfer : undefined,
        card: hasAny(cardDetails) ? cardDetails : undefined,
        ...locationOf(element),
    }
}

function payment(settlement: XmlElement | undefined): XmlInvoicePayment {
    const means = all(settlement, 'ram:SpecifiedTradeSettlementPaymentMeans')
    const directDebit = {
        mandateReference: valueOf(
            firstIn(
                all(settlement, 'ram:SpecifiedTradePaymentTerms'),
                'ram:DirectDebitMandateID',
            ),
        ),
        creditorId: text(settlement, 'ram:CreditorReferenceID'),
        debitedAccountId: valueOf(
            firstIn(
                means,
                'ram:PayerPartyDebtorFinancialAccount',
                'ram:IBANID',
            ),
        ),
    }
    return {
        means: means.map(paymentMeans),
        remittanceInformation: text(settlement, 'ram:PaymentReference'),
        directDebit: hasAny(directDebit) ? directDebit : undefined,
    }
}

function totals(
    settlement: XmlElement | undefined,
    currency: XmlInvoiceValue | undefined,
): XmlInvoiceTotals {
    const summation = first(
        settlement,
        'ram:SpecifiedTradeSettlementHeaderMonetarySummation',
    )
    const amount = (name: string) => amountOf(first(summation, name))
    // A second amount can repeat the VAT in the currency of the tax office.
    const taxTotals = all(summation, 'ram:TaxTotalAmount')
    const taxTotal =
        taxTotals.find(
            (total) =>
                attributeOf(total, 'currencyID')?.value === currency?.value,
        ) ?? taxTotals[0]
    return {
        lineNetAmount: amount('ram:LineTotalAmount'),
        allowanceTotal: amount('ram:AllowanceTotalAmount'),
        chargeTotal: amount('ram:ChargeTotalAmount'),
        taxExclusive: amount('ram:TaxBasisTotalAmount'),
        taxTotal: amountOf(taxTotal),
        taxTotalInTaxCurrency: amountOf(
            taxTotals.find((total) => total !== taxTotal),
        ),
        taxInclusive: amount('ram:GrandTotalAmount'),
        prepaidAmount: amount('ram:TotalPrepaidAmount'),
        roundingAmount: amount('ram:RoundingAmount'),
        payableAmount: amount('ram:DuePayableAmount'),
    }
}

const itemAttribute = (element: XmlElement): XmlInvoiceItemAttribute => ({
    name: text(element, 'ram:Description'),
    value: text(element, 'ram:Value'),
    ...locationOf(element),
})

function item(element: XmlElement | undefined): XmlInvoiceItem | undefined {
    if (element === undefined) return undefined
    return {
        name: text(element, 'ram:Name'),
        description: text(element, 'ram:Description'),
        sellerId: text(element, 'ram:SellerAssignedID'),
        buyerId: text(element, 'ram:BuyerAssignedID'),
        standardId: identifierOf(first(element, 'ram:GlobalID')),
        classifications: all(
            element,
            'ram:DesignatedProductClassification',
        ).flatMap(
            (classification) =>
                classificationOf(first(classification, 'ram:ClassCode')) ?? [],
        ),
        originCountry: text(element, 'ram:OriginTradeCountry', 'ram:ID'),
        attributes: all(element, 'ram:ApplicableProductCharacteristic').map(
            itemAttribute,
        ),
        ...locationOf(element),
    }
}

function line(element: XmlElement): XmlInvoiceLine {
    const document = first(element, 'ram:AssociatedDocumentLineDocument')
    const agreement = first(element, 'ram:SpecifiedLineTradeAgreement')
    const settlement = first(element, 'ram:SpecifiedLineTradeSettlement')
    const net = first(agreement, 'ram:NetPriceProductTradePrice')
    const gross = first(agreement, 'ram:GrossPriceProductTradePrice')
    return {
        id: text(document, 'ram:LineID'),
        note: text(document, 'ram:IncludedNote', 'ram:Content'),
        objectId: documentIdOf(
            documentsOfType(
                all(settlement, 'ram:AdditionalReferencedDocument'),
                '130',
            )[0],
        ),
        quantity: quantityOf(
            first(
                element,
                'ram:SpecifiedLineTradeDelivery',
                'ram:BilledQuantity',
            ),
        ),
        netAmount: amountOf(
            first(
                settlement,
                'ram:SpecifiedTradeSettlementLineMonetarySummation',
                'ram:LineTotalAmount',
            ),
        ),
        orderLineReference: text(
            agreement,
            'ram:BuyerOrderReferencedDocument',
            'ram:LineID',
        ),
        buyerAccountingReference: text(
            settlement,
            'ram:ReceivableSpecifiedTradeAccountingAccount',
            'ram:ID',
        ),
        period: period(first(settlement, 'ram:BillingSpecifiedPeriod')),
        ...splitCharges(
            all(settlement, 'ram:SpecifiedTradeAllowanceCharge').map(
                allowanceCharge,
            ),
        ),
        price: {
            netPrice: amountOf(first(net, 'ram:ChargeAmount')),
            discount: amountOf(
                first(
                    gross,
                    'ram:AppliedTradeAllowanceCharge',
                    'ram:ActualAmount',
                ),
            ),
            grossPrice: amountOf(first(gross, 'ram:ChargeAmount')),
            baseQuantity: quantityOf(
                first(net, 'ram:BasisQuantity') ??
                    first(gross, 'ram:BasisQuantity'),
            ),
        },
        tax: tax(first(settlement, 'ram:ApplicableTradeTax')),
        item: item(first(element, 'ram:SpecifiedTradeProduct')),
        ...locationOf(element),
    }
}

const note = (element: XmlElement): XmlInvoiceNote => ({
    subjectCode: text(element, 'ram:SubjectCode'),
    content: text(element, 'ram:Content'),
    ...locationOf(element),
})

const precedingInvoice = (element: XmlElement): XmlInvoicePrecedingInvoice => ({
    number: text(element, 'ram:IssuerAssignedID'),
    issueDate: date(first(element, 'ram:FormattedIssueDateTime')),
    ...locationOf(element),
})

/** A VAT breakdown: an `ram:ApplicableTradeTax` of the settlement. */
const taxSubtotal = (element: XmlElement): XmlInvoiceTaxSubtotal => ({
    tax: tax(element),
    taxableAmount: amountOf(first(element, 'ram:BasisAmount')),
    taxAmount: amountOf(first(element, 'ram:CalculatedAmount')),
    ...locationOf(element),
})

const supportingDocument = (
    element: XmlElement,
): XmlInvoiceSupportingDocument => ({
    id: text(element, 'ram:IssuerAssignedID'),
    description: text(element, 'ram:Name'),
    uri: text(element, 'ram:URIID'),
    attachment: binaryObjectOf(first(element, 'ram:AttachmentBinaryObject')),
    ...locationOf(element),
})

/** The invoice in a `rsm:CrossIndustryInvoice` element. */
export function readCii(root: XmlElement): XmlInvoice {
    const context = first(root, 'rsm:ExchangedDocumentContext')
    const header = first(root, 'rsm:ExchangedDocument')
    const transaction = first(root, 'rsm:SupplyChainTradeTransaction')
    const agreement = first(transaction, 'ram:ApplicableHeaderTradeAgreement')
    const deliveryTerms = first(
        transaction,
        'ram:ApplicableHeaderTradeDelivery',
    )
    const settlement = first(transaction, 'ram:ApplicableHeaderTradeSettlement')
    const documents = all(agreement, 'ram:AdditionalReferencedDocument')
    const terms = all(settlement, 'ram:SpecifiedTradePaymentTerms')
    const taxes = all(settlement, 'ram:ApplicableTradeTax')
    const specificationId = text(
        context,
        'ram:GuidelineSpecifiedDocumentContextParameter',
        'ram:ID',
    )
    const currency = text(settlement, 'ram:InvoiceCurrencyCode')
    return {
        syntax: 'cii',
        profile: profileOf(specificationId),
        specificationId,
        businessProcessId: text(
            context,
            'ram:BusinessProcessSpecifiedDocumentContextParameter',
            'ram:ID',
        ),
        number: text(header, 'ram:ID'),
        typeCode: text(header, 'ram:TypeCode'),
        issueDate: date(first(header, 'ram:IssueDateTime')),
        dueDate: date(firstIn(terms, 'ram:DueDateDateTime')),
        currency,
        taxCurrency: text(settlement, 'ram:TaxCurrencyCode'),
        taxPointDate: date(firstIn(taxes, 'ram:TaxPointDate')),
        taxPointDateCode: valueOf(firstIn(taxes, 'ram:DueDateTypeCode')),
        buyerReference: text(agreement, 'ram:BuyerReference'),
        projectReference: text(
            agreement,
            'ram:SpecifiedProcuringProject',
            'ram:ID',
        ),
        contractReference: text(
            agreement,
            'ram:ContractReferencedDocument',
            'ram:IssuerAssignedID',
        ),
        purchaseOrderReference: text(
            agreement,
            'ram:BuyerOrderReferencedDocument',
            'ram:IssuerAssignedID',
        ),
        salesOrderReference: text(
            agreement,
            'ram:SellerOrderReferencedDocument',
            'ram:IssuerAssignedID',
        ),
        receivingAdviceReference: text(
            deliveryTerms,
            'ram:ReceivingAdviceReferencedDocument',
            'ram:IssuerAssignedID',
        ),
        despatchAdviceReference: text(
            deliveryTerms,
            'ram:DespatchAdviceReferencedDocument',
            'ram:IssuerAssignedID',
        ),
        tenderOrLotReference: text(
            documentsOfType(documents, '50')[0],
            'ram:IssuerAssignedID',
        ),
        invoicedObjectId: documentIdOf(documentsOfType(documents, '130')[0]),
        buyerAccountingReference: text(
            settlement,
            'ram:ReceivableSpecifiedTradeAccountingAccount',
            'ram:ID',
        ),
        paymentTerms: valueOf(firstIn(terms, 'ram:Description')),
        notes: all(header, 'ram:IncludedNote').map(note),
        precedingInvoices: all(settlement, 'ram:InvoiceReferencedDocument').map(
            precedingInvoice,
        ),
        seller: party(first(agreement, 'ram:SellerTradeParty')),
        buyer: party(first(agreement, 'ram:BuyerTradeParty')),
        payee: party(first(settlement, 'ram:PayeeTradeParty')),
        taxRepresentative: party(
            first(agreement, 'ram:SellerTaxRepresentativeTradeParty'),
        ),
        delivery: delivery(deliveryTerms),
        invoicingPeriod: period(
            first(settlement, 'ram:BillingSpecifiedPeriod'),
        ),
        payment: payment(settlement),
        ...splitCharges(
            all(settlement, 'ram:SpecifiedTradeAllowanceCharge').map(
                allowanceCharge,
            ),
        ),
        totals: totals(settlement, currency),
        taxBreakdown: taxes.map(taxSubtotal),
        supportingDocuments: documentsOfType(documents, '916').map(
            supportingDocument,
        ),
        lines: all(transaction, 'ram:IncludedSupplyChainTradeLineItem').map(
            line,
        ),
        ...locationOf(root),
    }
}
