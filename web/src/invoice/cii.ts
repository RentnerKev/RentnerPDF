import { invoiceProfileCache } from './profile-cache.ts'
import type {
    Invoice,
    InvoiceLineAllowance,
    InvoiceProfile,
    InvoiceTax,
} from './Types/invoice.types.ts'
import { assertValidInvoice } from './validation.ts'
import {
    billingProcess,
    en16931Guideline,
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
        xmlGroup('ram:PostalTradeAddress', [
            xmlText('ram:PostcodeCode', address.postalCode),
            xmlText('ram:LineOne', address.line1),
            xmlText('ram:LineTwo', address.line2),
            xmlText('ram:CityName', address.city),
            xmlText('ram:CountryID', address.countryCode),
        ]),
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
                  xmlText('ram:RateApplicablePercent', tax.rate),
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

function ciiLine(line: Invoice['lines'][number]): string {
    return xmlGroup('ram:IncludedSupplyChainTradeLineItem', [
        xmlGroup('ram:AssociatedDocumentLineDocument', [
            xmlText('ram:LineID', line.id),
        ]),
        xmlGroup('ram:SpecifiedTradeProduct', [xmlText('ram:Name', line.name)]),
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
                xmlText('ram:RateApplicablePercent', line.tax.rate),
            ]),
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

function ciiPayment(payment: NonNullable<Invoice['payment']>): string {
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

function ciiSettlement(invoice: Invoice): string {
    const { currency, dueDate, payment, paymentTerms, totals } = invoice
    return xmlGroup('ram:ApplicableHeaderTradeSettlement', [
        xmlText('ram:PaymentReference', payment?.reference),
        xmlText('ram:InvoiceCurrencyCode', currency),
        payment === undefined ? '' : ciiPayment(payment),
        ...invoice.taxBreakdown.map(ciiTaxSubtotal),
        ...ciiAllowances(invoice),
        dueDate === undefined && paymentTerms === undefined
            ? ''
            : xmlGroup('ram:SpecifiedTradePaymentTerms', [
                  xmlText('ram:Description', paymentTerms),
                  dueDate === undefined
                      ? ''
                      : ciiDate('ram:DueDateDateTime', dueDate),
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
    ])
}

function invoiceToCii(invoice: Invoice, profile: InvoiceProfile): string {
    const { deliveryDate } = invoice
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
                xmlText(
                    'ram:TypeCode',
                    invoice.type === 'credit-note' ? '381' : '380',
                ),
                ciiDate('ram:IssueDateTime', invoice.issueDate),
                ...invoice.notes.map((note) =>
                    xmlGroup('ram:IncludedNote', [
                        xmlText('ram:Content', note),
                    ]),
                ),
            ]),
            xmlGroup('rsm:SupplyChainTradeTransaction', [
                ...invoice.lines.map(ciiLine),
                xmlGroup('ram:ApplicableHeaderTradeAgreement', [
                    xmlText('ram:BuyerReference', invoice.buyerReference),
                    ciiParty('ram:SellerTradeParty', invoice.seller),
                    ciiParty('ram:BuyerTradeParty', invoice.buyer),
                ]),
                // The CII schema requires this group even without delivery data.
                xmlGroup('ram:ApplicableHeaderTradeDelivery', [
                    deliveryDate === undefined
                        ? ''
                        : xmlGroup('ram:ActualDeliverySupplyChainEvent', [
                              ciiDate('ram:OccurrenceDateTime', deliveryDate),
                          ]),
                ]),
                ciiSettlement(invoice),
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

/** Validates and serializes a CII invoice for either supported profile. */
export function validatedInvoiceToCii(
    invoice: Invoice,
    profile: InvoiceProfile,
): string {
    const cache = invoiceProfileCache(invoice, profile)
    if (cache?.cii !== undefined) return cache.cii
    assertValidInvoice(invoice, profile)
    const cii = invoiceToCii(invoice, profile)
    if (cache !== undefined) cache.cii = cii
    return cii
}
