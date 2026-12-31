import { invoiceTypeCodes } from './codes.ts'
import { inputRule } from './issues.ts'
import { invoiceProfileCache } from './profile-cache.ts'
import type {
    Invoice,
    InvoiceAddress,
    InvoiceIssue,
    InvoiceLineAllowance,
    InvoicePeriod,
    InvoicePrecedingInvoice,
    InvoiceProfile,
    InvoiceTax,
} from './Types/invoice.types.ts'
import { assertValidInvoice } from './validation.ts'
import { itemRate } from './vat-categories.ts'
import {
    billingProcess,
    en16931Guideline,
    openPaymentCode,
    xmlDeclaration,
    xmlGroup,
    xmlText,
    xrechnungGuideline,
} from './xml.ts'

function ciiDate(name: string, date: string): string {
    return xmlGroup(name, [
        xmlText('udt:DateTimeString', date.replaceAll('-', ''), {
            format: '102',
        }),
    ])
}

function ciiPeriod(period: InvoicePeriod | undefined): string {
    if (period === undefined) return ''
    const { start, end } = period
    return xmlGroup('ram:BillingSpecifiedPeriod', [
        start === undefined ? '' : ciiDate('ram:StartDateTime', start),
        end === undefined ? '' : ciiDate('ram:EndDateTime', end),
    ])
}

/** A reference to another document by its number. */
function ciiReference(name: string, id: string | undefined): string {
    return id === undefined
        ? ''
        : xmlGroup(name, [xmlText('ram:IssuerAssignedID', id)])
}

function ciiPrecedingInvoice({
    number,
    issueDate,
}: InvoicePrecedingInvoice): string {
    return xmlGroup('ram:InvoiceReferencedDocument', [
        xmlText('ram:IssuerAssignedID', number),
        issueDate === undefined
            ? ''
            : xmlGroup('ram:FormattedIssueDateTime', [
                  xmlText('qdt:DateTimeString', issueDate.replaceAll('-', ''), {
                      'xmlns:qdt':
                          'urn:un:unece:uncefact:data:standard:QualifiedDataType:100',
                      format: '102',
                  }),
              ]),
    ])
}

function ciiAddress(address: InvoiceAddress): string {
    return xmlGroup('ram:PostalTradeAddress', [
        xmlText('ram:PostcodeCode', address.postalCode),
        xmlText('ram:LineOne', address.line1),
        xmlText('ram:LineTwo', address.line2),
        xmlText('ram:CityName', address.city),
        xmlText('ram:CountryID', address.countryCode),
    ])
}

function taxRegistration(id: string | undefined, schemeID: string): string {
    return id === undefined
        ? ''
        : xmlGroup('ram:SpecifiedTaxRegistration', [
              xmlText('ram:ID', id, { schemeID }),
          ])
}

function ciiParty(name: string, party: Invoice['seller']): string {
    const { address, contact, electronicAddress } = party
    return xmlGroup(name, [
        xmlText('ram:ID', party.id),
        xmlText('ram:Name', party.name),
        party.legalRegistrationId === undefined
            ? ''
            : xmlGroup('ram:SpecifiedLegalOrganization', [
                  xmlText('ram:ID', party.legalRegistrationId),
              ]),
        contact === undefined
            ? ''
            : xmlGroup('ram:DefinedTradeContact', [
                  xmlText('ram:PersonName', contact.name),
                  xmlGroup('ram:TelephoneUniversalCommunication', [
                      xmlText('ram:CompleteNumber', contact.telephone),
                  ]),
                  xmlGroup('ram:EmailURIUniversalCommunication', [
                      xmlText('ram:URIID', contact.email),
                  ]),
              ]),
        ciiAddress(address),
        electronicAddress === undefined
            ? ''
            : xmlGroup('ram:URIUniversalCommunication', [
                  xmlText('ram:URIID', electronicAddress.id, {
                      schemeID: electronicAddress.scheme,
                  }),
              ]),
        taxRegistration(party.vatId, 'VA'),
        taxRegistration(party.taxRegistrationId, 'FC'),
    ])
}

/** An allowance or charge; only those of the whole invoice have a VAT. */
function ciiAllowance(
    entry: InvoiceLineAllowance & { readonly tax?: InvoiceTax },
    isCharge: boolean,
): string {
    const { tax } = entry
    return xmlGroup('ram:SpecifiedTradeAllowanceCharge', [
        xmlGroup('ram:ChargeIndicator', [
            xmlText('udt:Indicator', String(isCharge)),
        ]),
        xmlText('ram:CalculationPercent', entry.percentage),
        xmlText('ram:BasisAmount', entry.baseAmount),
        xmlText('ram:ActualAmount', entry.amount),
        xmlText('ram:ReasonCode', entry.reasonCode),
        xmlText('ram:Reason', entry.reason),
        tax === undefined
            ? ''
            : xmlGroup('ram:CategoryTradeTax', [
                  xmlText('ram:TypeCode', 'VAT'),
                  xmlText('ram:CategoryCode', tax.category),
                  xmlText('ram:RateApplicablePercent', itemRate(tax)),
              ]),
    ])
}

function ciiAllowances({
    allowances,
    charges,
}: Pick<Invoice['lines'][number] | Invoice, 'allowances' | 'charges'>) {
    return [
        ...allowances.map((entry) => ciiAllowance(entry, false)),
        ...charges.map((entry) => ciiAllowance(entry, true)),
    ]
}

function ciiProduct(line: Invoice['lines'][number]): string {
    const { standardId } = line
    return xmlGroup('ram:SpecifiedTradeProduct', [
        standardId === undefined
            ? ''
            : xmlText('ram:GlobalID', standardId.id, {
                  schemeID: standardId.scheme,
              }),
        xmlText('ram:SellerAssignedID', line.sellerItemId),
        xmlText('ram:BuyerAssignedID', line.buyerItemId),
        xmlText('ram:Name', line.name),
        xmlText('ram:Description', line.description),
    ])
}

function ciiLine(line: Invoice['lines'][number]): string {
    return xmlGroup('ram:IncludedSupplyChainTradeLineItem', [
        xmlGroup('ram:AssociatedDocumentLineDocument', [
            xmlText('ram:LineID', line.id),
        ]),
        ciiProduct(line),
        xmlGroup('ram:SpecifiedLineTradeAgreement', [
            xmlGroup('ram:NetPriceProductTradePrice', [
                xmlText('ram:ChargeAmount', line.unitPrice),
            ]),
        ]),
        xmlGroup('ram:SpecifiedLineTradeDelivery', [
            xmlText('ram:BilledQuantity', line.quantity, {
                unitCode: line.unitCode,
            }),
        ]),
        xmlGroup('ram:SpecifiedLineTradeSettlement', [
            xmlGroup('ram:ApplicableTradeTax', [
                xmlText('ram:TypeCode', 'VAT'),
                xmlText('ram:CategoryCode', line.tax.category),
                xmlText('ram:RateApplicablePercent', itemRate(line.tax)),
            ]),
            ciiPeriod(line.period),
            ...ciiAllowances(line),
            xmlGroup('ram:SpecifiedTradeSettlementLineMonetarySummation', [
                xmlText('ram:LineTotalAmount', line.netAmount),
            ]),
        ]),
    ])
}

function ciiTaxSubtotal(subtotal: Invoice['taxBreakdown'][number]): string {
    const { tax } = subtotal
    return xmlGroup('ram:ApplicableTradeTax', [
        xmlText('ram:CalculatedAmount', subtotal.taxAmount),
        xmlText('ram:TypeCode', 'VAT'),
        xmlText('ram:ExemptionReason', tax.exemptionReason),
        xmlText('ram:BasisAmount', subtotal.taxableAmount),
        xmlText('ram:CategoryCode', tax.category),
        xmlText('ram:ExemptionReasonCode', tax.exemptionReasonCode),
        xmlText('ram:RateApplicablePercent', tax.rate),
    ])
}

function ciiPayment(payment: Invoice['payment']): string {
    if (payment === undefined)
        return xmlGroup('ram:SpecifiedTradeSettlementPaymentMeans', [
            xmlText('ram:TypeCode', openPaymentCode),
        ])
    const { debitedIban } = payment
    if (payment.meansCode === '59') {
        return xmlGroup('ram:SpecifiedTradeSettlementPaymentMeans', [
            xmlText('ram:TypeCode', payment.meansCode),
            debitedIban === undefined
                ? ''
                : xmlGroup('ram:PayerPartyDebtorFinancialAccount', [
                      xmlText('ram:IBANID', debitedIban),
                  ]),
        ])
    }
    return xmlGroup('ram:SpecifiedTradeSettlementPaymentMeans', [
        xmlText('ram:TypeCode', payment.meansCode),
        xmlGroup('ram:PayeePartyCreditorFinancialAccount', [
            xmlText('ram:IBANID', payment.iban),
            xmlText('ram:AccountName', payment.accountName),
        ]),
        payment.bic === undefined
            ? ''
            : xmlGroup('ram:PayeeSpecifiedCreditorFinancialInstitution', [
                  xmlText('ram:BICID', payment.bic),
              ]),
    ])
}

function ciiSettlement(invoice: Invoice, xrechnung: boolean): string {
    const { currency, dueDate, payment, paymentTerms, totals } = invoice
    const mandateReference = payment?.mandateReference
    return xmlGroup('ram:ApplicableHeaderTradeSettlement', [
        xmlText('ram:CreditorReferenceID', payment?.creditorId),
        xmlText('ram:PaymentReference', payment?.reference),
        xmlText('ram:InvoiceCurrencyCode', currency),
        payment !== undefined || xrechnung ? ciiPayment(payment) : '',
        ...invoice.taxBreakdown.map(ciiTaxSubtotal),
        ciiPeriod(invoice.invoicingPeriod),
        ...ciiAllowances(invoice),
        dueDate === undefined &&
        paymentTerms === undefined &&
        mandateReference === undefined
            ? ''
            : xmlGroup('ram:SpecifiedTradePaymentTerms', [
                  xmlText('ram:Description', paymentTerms),
                  dueDate === undefined
                      ? ''
                      : ciiDate('ram:DueDateDateTime', dueDate),
                  xmlText('ram:DirectDebitMandateID', mandateReference),
              ]),
        xmlGroup('ram:SpecifiedTradeSettlementHeaderMonetarySummation', [
            xmlText('ram:LineTotalAmount', totals.lineNetAmount),
            invoice.charges.length === 0
                ? ''
                : xmlText('ram:ChargeTotalAmount', totals.chargeTotal),
            invoice.allowances.length === 0
                ? ''
                : xmlText('ram:AllowanceTotalAmount', totals.allowanceTotal),
            xmlText('ram:TaxBasisTotalAmount', totals.taxExclusive),
            xmlText('ram:TaxTotalAmount', totals.taxTotal, {
                currencyID: currency,
            }),
            xmlText('ram:GrandTotalAmount', totals.taxInclusive),
            xmlText('ram:TotalPrepaidAmount', invoice.prepaidAmount),
            xmlText('ram:DuePayableAmount', totals.payableAmount),
        ]),
        ...invoice.precedingInvoices.map(ciiPrecedingInvoice),
    ])
}

function ciiAgreement(invoice: Invoice): string {
    const { projectReference } = invoice
    return xmlGroup('ram:ApplicableHeaderTradeAgreement', [
        xmlText('ram:BuyerReference', invoice.buyerReference),
        ciiParty('ram:SellerTradeParty', invoice.seller),
        ciiParty('ram:BuyerTradeParty', invoice.buyer),
        ciiReference(
            'ram:SellerOrderReferencedDocument',
            invoice.salesOrderReference,
        ),
        ciiReference(
            'ram:BuyerOrderReferencedDocument',
            invoice.purchaseOrderReference,
        ),
        ciiReference(
            'ram:ContractReferencedDocument',
            invoice.contractReference,
        ),
        projectReference === undefined
            ? ''
            : xmlGroup('ram:SpecifiedProcuringProject', [
                  xmlText('ram:ID', projectReference),
                  // The schema requires a name, and Factur-X uses this one.
                  xmlText('ram:Name', 'Project reference'),
              ]),
    ])
}

/** The CII schema requires this group even without delivery data. */
function ciiDelivery(invoice: Invoice): string {
    const { delivery, deliveryDate } = invoice
    return xmlGroup('ram:ApplicableHeaderTradeDelivery', [
        delivery === undefined
            ? ''
            : xmlGroup('ram:ShipToTradeParty', [
                  xmlText('ram:Name', delivery.partyName),
                  ciiAddress(delivery.address),
              ]),
        deliveryDate === undefined
            ? ''
            : xmlGroup('ram:ActualDeliverySupplyChainEvent', [
                  ciiDate('ram:OccurrenceDateTime', deliveryDate),
              ]),
        ciiReference(
            'ram:DespatchAdviceReferencedDocument',
            invoice.despatchAdviceReference,
        ),
    ])
}

function invoiceToCii(invoice: Invoice, profile: InvoiceProfile): string {
    const xrechnung = profile === 'XRECHNUNG'
    const root = xmlGroup(
        'rsm:CrossIndustryInvoice',
        [
            xmlGroup('rsm:ExchangedDocumentContext', [
                xrechnung
                    ? xmlGroup(
                          'ram:BusinessProcessSpecifiedDocumentContextParameter',
                          [xmlText('ram:ID', billingProcess)],
                      )
                    : '',
                xmlGroup('ram:GuidelineSpecifiedDocumentContextParameter', [
                    xmlText(
                        'ram:ID',
                        xrechnung ? xrechnungGuideline : en16931Guideline,
                    ),
                ]),
            ]),
            xmlGroup('rsm:ExchangedDocument', [
                xmlText('ram:ID', invoice.number),
                xmlText('ram:TypeCode', invoiceTypeCodes[invoice.type]),
                ciiDate('ram:IssueDateTime', invoice.issueDate),
                ...invoice.notes.map((note) =>
                    xmlGroup('ram:IncludedNote', [
                        xmlText('ram:Content', note),
                    ]),
                ),
            ]),
            xmlGroup('rsm:SupplyChainTradeTransaction', [
                ...invoice.lines.map(ciiLine),
                ciiAgreement(invoice),
                ciiDelivery(invoice),
                ciiSettlement(invoice, xrechnung),
            ]),
        ],
        {
            'xmlns:rsm':
                'urn:un:unece:uncefact:data:standard:CrossIndustryInvoice:100',
            'xmlns:ram':
                'urn:un:unece:uncefact:data:standard:ReusableAggregateBusinessInformationEntity:100',
            'xmlns:udt':
                'urn:un:unece:uncefact:data:standard:UnqualifiedDataType:100',
        },
    )
    return xmlDeclaration + root
}

/** The CII schema of EN 16931 and XRechnung has one preceding invoice at most. */
function ciiIssues({ precedingInvoices }: Invoice): readonly InvoiceIssue[] {
    if (precedingInvoices.length < 2) return []
    return [
        {
            rule: inputRule,
            path: 'precedingInvoices',
            message:
                'CII, the syntax of a PDF with an invoice, has room for one preceding invoice. Write several with the format "xrechnung-ubl"',
        },
    ]
}

/** Validates and serializes a CII invoice for either supported profile. */
export function validatedInvoiceToCii(
    invoice: Invoice,
    profile: InvoiceProfile,
): string {
    const cache = invoiceProfileCache(invoice, profile)
    if (cache?.cii !== undefined) return cache.cii
    assertValidInvoice(invoice, profile, ciiIssues)
    const cii = invoiceToCii(invoice, profile)
    if (cache !== undefined) cache.cii = cii
    return cii
}
