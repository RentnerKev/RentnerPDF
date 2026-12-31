import { invoiceTypeCodes } from './codes.ts'
import type {
    Invoice,
    InvoiceAddress,
    InvoiceLineAllowance,
    InvoicePeriod,
    InvoiceTax,
} from './Types/invoice.types.ts'
import { itemRate } from './vat-categories.ts'
import {
    billingProcess,
    openPaymentCode,
    xmlDeclaration,
    xmlGroup,
    xmlText,
    xrechnungGuideline,
} from './xml.ts'

function ublTaxScheme(id: string): string {
    return xmlGroup('cac:TaxScheme', [xmlText('cbc:ID', id)])
}

function ublTaxRegistration(id: string | undefined, scheme: string): string {
    return id === undefined
        ? ''
        : xmlGroup('cac:PartyTaxScheme', [
              xmlText('cbc:CompanyID', id),
              ublTaxScheme(scheme),
          ])
}

function ublAddress(name: string, address: InvoiceAddress): string {
    return xmlGroup(name, [
        xmlText('cbc:StreetName', address.line1),
        xmlText('cbc:AdditionalStreetName', address.line2),
        xmlText('cbc:CityName', address.city),
        xmlText('cbc:PostalZone', address.postalCode),
        xmlGroup('cac:Country', [
            xmlText('cbc:IdentificationCode', address.countryCode),
        ]),
    ])
}

function ublPeriod(period: InvoicePeriod | undefined): string {
    return period === undefined
        ? ''
        : xmlGroup('cac:InvoicePeriod', [
              xmlText('cbc:StartDate', period.start),
              xmlText('cbc:EndDate', period.end),
          ])
}

/** A group with the identifier of a document, a project or an item. */
function ublReference(
    name: string,
    id: string | undefined,
    typeCode?: string,
): string {
    return id === undefined
        ? ''
        : xmlGroup(name, [
              xmlText('cbc:ID', id),
              xmlText('cbc:DocumentTypeCode', typeCode),
          ])
}

/** The references in the order that the schema requires. */
function ublReferences(invoice: Invoice, creditNote: boolean): string[] {
    const { projectReference, purchaseOrderReference, salesOrderReference } =
        invoice
    return [
        purchaseOrderReference === undefined &&
        salesOrderReference === undefined
            ? ''
            : xmlGroup('cac:OrderReference', [
                  // UBL requires the number of the purchase order. Without
                  // one, Peppol BIS Billing writes this value.
                  xmlText('cbc:ID', purchaseOrderReference ?? 'NA'),
                  xmlText('cbc:SalesOrderID', salesOrderReference),
              ]),
        ...invoice.precedingInvoices.map(({ number, issueDate }) =>
            xmlGroup('cac:BillingReference', [
                xmlGroup('cac:InvoiceDocumentReference', [
                    xmlText('cbc:ID', number),
                    xmlText('cbc:IssueDate', issueDate),
                ]),
            ]),
        ),
        ublReference(
            'cac:DespatchDocumentReference',
            invoice.despatchAdviceReference,
        ),
        ublReference(
            'cac:ContractDocumentReference',
            invoice.contractReference,
        ),
        // A credit note has no element for the project.
        creditNote
            ? ublReference(
                  'cac:AdditionalDocumentReference',
                  projectReference,
                  '50',
              )
            : ublReference('cac:ProjectReference', projectReference),
    ]
}

function ublDelivery({ delivery, deliveryDate }: Invoice): string {
    if (delivery === undefined && deliveryDate === undefined) return ''
    return xmlGroup('cac:Delivery', [
        xmlText('cbc:ActualDeliveryDate', deliveryDate),
        delivery === undefined
            ? ''
            : xmlGroup('cac:DeliveryLocation', [
                  ublAddress('cac:Address', delivery.address),
              ]),
        delivery?.partyName === undefined
            ? ''
            : xmlGroup('cac:DeliveryParty', [
                  xmlGroup('cac:PartyName', [
                      xmlText('cbc:Name', delivery.partyName),
                  ]),
              ]),
    ])
}

/** `creditorId` is the SEPA creditor identifier of a seller who collects. */
function ublParty(
    name: string,
    party: Invoice['seller'],
    creditorId?: string,
): string {
    const { address, contact, electronicAddress } = party
    return xmlGroup(name, [
        xmlGroup('cac:Party', [
            electronicAddress === undefined
                ? ''
                : xmlText('cbc:EndpointID', electronicAddress.id, {
                      schemeID: electronicAddress.scheme,
                  }),
            party.id === undefined
                ? ''
                : xmlGroup('cac:PartyIdentification', [
                      xmlText('cbc:ID', party.id),
                  ]),
            creditorId === undefined
                ? ''
                : xmlGroup('cac:PartyIdentification', [
                      xmlText('cbc:ID', creditorId, { schemeID: 'SEPA' }),
                  ]),
            ublAddress('cac:PostalAddress', address),
            ublTaxRegistration(party.vatId, 'VAT'),
            ublTaxRegistration(party.taxRegistrationId, 'FC'),
            xmlGroup('cac:PartyLegalEntity', [
                xmlText('cbc:RegistrationName', party.name),
                xmlText('cbc:CompanyID', party.legalRegistrationId),
            ]),
            contact === undefined
                ? ''
                : xmlGroup('cac:Contact', [
                      xmlText('cbc:Name', contact.name),
                      xmlText('cbc:Telephone', contact.telephone),
                      xmlText('cbc:ElectronicMail', contact.email),
                  ]),
        ]),
    ])
}

/** An allowance or charge; only those of the whole invoice have a VAT. */
function ublAllowance(
    entry: InvoiceLineAllowance & { readonly tax?: InvoiceTax },
    isCharge: boolean,
    currencyID: string,
): string {
    const { tax } = entry
    return xmlGroup('cac:AllowanceCharge', [
        xmlText('cbc:ChargeIndicator', String(isCharge)),
        xmlText('cbc:AllowanceChargeReasonCode', entry.reasonCode),
        xmlText('cbc:AllowanceChargeReason', entry.reason),
        xmlText('cbc:MultiplierFactorNumeric', entry.percentage),
        xmlText('cbc:Amount', entry.amount, { currencyID }),
        xmlText('cbc:BaseAmount', entry.baseAmount, { currencyID }),
        tax === undefined
            ? ''
            : xmlGroup('cac:TaxCategory', [
                  xmlText('cbc:ID', tax.category),
                  xmlText('cbc:Percent', itemRate(tax)),
                  ublTaxScheme('VAT'),
              ]),
    ])
}

function ublAllowances(
    {
        allowances,
        charges,
    }: Pick<Invoice['lines'][number] | Invoice, 'allowances' | 'charges'>,
    currencyID: string,
) {
    return [
        ...allowances.map((entry) => ublAllowance(entry, false, currencyID)),
        ...charges.map((entry) => ublAllowance(entry, true, currencyID)),
    ]
}

function ublItem(line: Invoice['lines'][number]): string {
    const { standardId } = line
    return xmlGroup('cac:Item', [
        xmlText('cbc:Description', line.description),
        xmlText('cbc:Name', line.name),
        ublReference('cac:BuyersItemIdentification', line.buyerItemId),
        ublReference('cac:SellersItemIdentification', line.sellerItemId),
        standardId === undefined
            ? ''
            : xmlGroup('cac:StandardItemIdentification', [
                  xmlText('cbc:ID', standardId.id, {
                      schemeID: standardId.scheme,
                  }),
              ]),
        xmlGroup('cac:ClassifiedTaxCategory', [
            xmlText('cbc:ID', line.tax.category),
            xmlText('cbc:Percent', itemRate(line.tax)),
            ublTaxScheme('VAT'),
        ]),
    ])
}

function ublLine(
    line: Invoice['lines'][number],
    creditNote: boolean,
    currencyID: string,
): string {
    return xmlGroup(creditNote ? 'cac:CreditNoteLine' : 'cac:InvoiceLine', [
        xmlText('cbc:ID', line.id),
        xmlText(
            creditNote ? 'cbc:CreditedQuantity' : 'cbc:InvoicedQuantity',
            line.quantity,
            { unitCode: line.unitCode },
        ),
        xmlText('cbc:LineExtensionAmount', line.netAmount, { currencyID }),
        ublPeriod(line.period),
        ...ublAllowances(line, currencyID),
        ublItem(line),
        xmlGroup('cac:Price', [
            xmlText('cbc:PriceAmount', line.unitPrice, { currencyID }),
        ]),
    ])
}

function ublTaxSubtotal(
    subtotal: Invoice['taxBreakdown'][number],
    currencyID: string,
): string {
    const { tax } = subtotal
    return xmlGroup('cac:TaxSubtotal', [
        xmlText('cbc:TaxableAmount', subtotal.taxableAmount, { currencyID }),
        xmlText('cbc:TaxAmount', subtotal.taxAmount, { currencyID }),
        xmlGroup('cac:TaxCategory', [
            xmlText('cbc:ID', tax.category),
            xmlText('cbc:Percent', tax.rate),
            xmlText('cbc:TaxExemptionReasonCode', tax.exemptionReasonCode),
            xmlText('cbc:TaxExemptionReason', tax.exemptionReason),
            ublTaxScheme('VAT'),
        ]),
    ])
}

function ublPayment(
    payment: Invoice['payment'],
    dueDate: string | undefined,
): string {
    if (payment === undefined)
        return xmlGroup('cac:PaymentMeans', [
            xmlText('cbc:PaymentMeansCode', openPaymentCode),
            xmlText('cbc:PaymentDueDate', dueDate),
        ])
    return xmlGroup('cac:PaymentMeans', [
        xmlText('cbc:PaymentMeansCode', payment.meansCode),
        xmlText('cbc:PaymentDueDate', dueDate),
        xmlText('cbc:PaymentID', payment.reference),
        payment.meansCode === '59'
            ? xmlGroup('cac:PaymentMandate', [
                  xmlText('cbc:ID', payment.mandateReference),
                  payment.debitedIban === undefined
                      ? ''
                      : xmlGroup('cac:PayerFinancialAccount', [
                            xmlText('cbc:ID', payment.debitedIban),
                        ]),
              ])
            : xmlGroup('cac:PayeeFinancialAccount', [
                  xmlText('cbc:ID', payment.iban),
                  xmlText('cbc:Name', payment.accountName),
                  payment.bic === undefined
                      ? ''
                      : xmlGroup('cac:FinancialInstitutionBranch', [
                            xmlText('cbc:ID', payment.bic),
                        ]),
              ]),
    ])
}

export function invoiceToUbl(invoice: Invoice): string {
    const {
        currency: currencyID,
        dueDate,
        payment,
        paymentTerms,
        totals,
    } = invoice
    const creditNote = invoice.type === 'credit-note'
    const document = creditNote ? 'CreditNote' : 'Invoice'

    const root = xmlGroup(
        document,
        [
            xmlText('cbc:CustomizationID', xrechnungGuideline),
            xmlText('cbc:ProfileID', billingProcess),
            xmlText('cbc:ID', invoice.number),
            xmlText('cbc:IssueDate', invoice.issueDate),
            xmlText('cbc:DueDate', creditNote ? undefined : dueDate),
            xmlText(
                creditNote ? 'cbc:CreditNoteTypeCode' : 'cbc:InvoiceTypeCode',
                invoiceTypeCodes[invoice.type],
            ),
            ...invoice.notes.map((note) => xmlText('cbc:Note', note)),
            xmlText('cbc:DocumentCurrencyCode', currencyID),
            xmlText('cbc:BuyerReference', invoice.buyerReference),
            ublPeriod(invoice.invoicingPeriod),
            ...ublReferences(invoice, creditNote),
            ublParty(
                'cac:AccountingSupplierParty',
                invoice.seller,
                payment?.creditorId,
            ),
            ublParty('cac:AccountingCustomerParty', invoice.buyer),
            ublDelivery(invoice),
            ublPayment(payment, creditNote ? dueDate : undefined),
            paymentTerms === undefined
                ? ''
                : xmlGroup('cac:PaymentTerms', [
                      xmlText('cbc:Note', paymentTerms),
                  ]),
            ...ublAllowances(invoice, currencyID),
            xmlGroup('cac:TaxTotal', [
                xmlText('cbc:TaxAmount', totals.taxTotal, { currencyID }),
                ...invoice.taxBreakdown.map((subtotal) =>
                    ublTaxSubtotal(subtotal, currencyID),
                ),
            ]),
            xmlGroup('cac:LegalMonetaryTotal', [
                xmlText('cbc:LineExtensionAmount', totals.lineNetAmount, {
                    currencyID,
                }),
                xmlText('cbc:TaxExclusiveAmount', totals.taxExclusive, {
                    currencyID,
                }),
                xmlText('cbc:TaxInclusiveAmount', totals.taxInclusive, {
                    currencyID,
                }),
                xmlText(
                    'cbc:AllowanceTotalAmount',
                    invoice.allowances.length === 0
                        ? undefined
                        : totals.allowanceTotal,
                    { currencyID },
                ),
                xmlText(
                    'cbc:ChargeTotalAmount',
                    invoice.charges.length === 0
                        ? undefined
                        : totals.chargeTotal,
                    { currencyID },
                ),
                xmlText('cbc:PrepaidAmount', invoice.prepaidAmount, {
                    currencyID,
                }),
                xmlText('cbc:PayableAmount', totals.payableAmount, {
                    currencyID,
                }),
            ]),
            ...invoice.lines.map((line) =>
                ublLine(line, creditNote, currencyID),
            ),
        ],
        {
            xmlns: `urn:oasis:names:specification:ubl:schema:xsd:${document}-2`,
            'xmlns:cac':
                'urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2',
            'xmlns:cbc':
                'urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2',
        },
    )
    return xmlDeclaration + root
}
