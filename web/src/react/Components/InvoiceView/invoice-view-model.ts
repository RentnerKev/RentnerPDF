// The sections of the invoice view from the model of readXmlInvoice(). Each
// one keeps to what the invoice contains.
import type {
    XmlInvoice,
    XmlInvoiceAddress,
    XmlInvoiceAllowanceCharge,
    XmlInvoiceAmount,
    XmlInvoiceLine,
    XmlInvoiceParty,
    XmlInvoicePaymentMeans,
    XmlInvoicePrice,
    XmlInvoiceSupportingDocument,
    XmlInvoiceTax,
} from '../../../invoice/Types/xml-invoice.types.ts'
import type { ViewerText } from '../PdfViewer/Types/viewer-language.types.ts'
import {
    documentTypes,
    paymentMeans,
    syntaxName,
    taxCategories,
} from './invoice-codes.ts'
import {
    accountText,
    amountText,
    codeText,
    countryText,
    currencyText,
    dateText,
    describedText,
    identifierText,
    joinedText,
    periodText,
    plainText,
    quantityText,
    rateText,
} from './invoice-text.ts'
import type {
    InvoiceAllowanceChargeRow,
    InvoiceField,
    InvoiceFieldGroup,
    InvoiceLineRow,
    InvoiceSectionKey,
    InvoiceText,
    InvoiceViewModel,
} from './Types/invoice-view.types.ts'

type Money = (
    amount: Parameters<typeof amountText>[1],
) => InvoiceText | undefined

/** A field with the values that exist, or undefined without any. */
function field(
    label: string,
    ...values: readonly (InvoiceText | undefined)[]
): InvoiceField | undefined {
    const present = values.filter((value) => value !== undefined)
    return present.length === 0 ? undefined : { label, values: present }
}

function fields(
    list: readonly (InvoiceField | undefined)[],
): readonly InvoiceField[] {
    return list.filter((entry) => entry !== undefined)
}

function group(
    title: string,
    list: readonly (InvoiceField | undefined)[],
): InvoiceFieldGroup | undefined {
    const present = fields(list)
    return present.length === 0 ? undefined : { title, fields: present }
}

const sectionTitles = {
    document: ['document', 'Document'],
    parties: ['parties', 'Parties'],
    delivery: ['delivery', 'Delivery'],
    references: ['references', 'References'],
    lines: ['lineItems', 'Line items'],
    allowanceCharges: ['allowancesCharges', 'Allowances and charges'],
    taxBreakdown: ['taxBreakdown', 'VAT breakdown'],
    totals: ['totals', 'Totals'],
    payment: ['payment', 'Payment'],
    notes: ['notes', 'Notes'],
} as const satisfies Record<InvoiceSectionKey, readonly [string, string]>

/** The title of a section of the view. */
export function sectionTitle(
    text: ViewerText,
    section: InvoiceSectionKey,
): string {
    const [key, english] = sectionTitles[section]
    return text(key, english)
}

/** The lines of an address, the country with its name. */
function addressLines(
    text: ViewerText,
    address: XmlInvoiceAddress | undefined,
) {
    return [
        plainText(address?.line1),
        plainText(address?.line2),
        plainText(address?.line3),
        joinedText(
            ' ',
            plainText(address?.postalCode),
            plainText(address?.city),
        ),
        plainText(address?.subdivision),
        countryText(text, address?.countryCode),
    ]
}

function partyGroup(
    text: ViewerText,
    title: string,
    party: XmlInvoiceParty | undefined,
) {
    return group(title, [
        field(text('partyName', 'Name'), plainText(party?.name)),
        field(
            text('tradingName', 'Trading name'),
            plainText(party?.tradingName),
        ),
        field(
            text('address', 'Address'),
            ...addressLines(text, party?.address),
        ),
        field(
            text('identifier', 'Identifier'),
            ...(party?.ids ?? []).map((id) => identifierText(text, id)),
        ),
        field(text('vatId', 'VAT ID'), plainText(party?.vatId)),
        field(
            text('taxRegistrationId', 'Tax number'),
            plainText(party?.taxRegistrationId),
        ),
        field(
            text('legalRegistrationId', 'Legal registration'),
            identifierText(text, party?.legalRegistrationId),
        ),
        field(
            text('legalInformation', 'Legal information'),
            plainText(party?.additionalLegalInformation),
        ),
        field(
            text('electronicAddress', 'Electronic address'),
            identifierText(text, party?.electronicAddress),
        ),
        field(
            text('contact', 'Contact'),
            plainText(party?.contact?.name),
            plainText(party?.contact?.telephone),
            plainText(party?.contact?.email),
        ),
    ])
}

/**
 * The VAT category code and rate, such as `S 19%`. The VAT breakdown names
 * the categories.
 */
function taxText(text: ViewerText, tax: XmlInvoiceTax | undefined) {
    return joinedText(' ', plainText(tax?.category), rateText(text, tax?.rate))
}

/** A percentage of a base amount. */
function basisText(
    text: ViewerText,
    entry: XmlInvoiceAllowanceCharge,
    money: Money,
) {
    return joinedText(
        ` ${text('percentageOf', 'of')} `,
        rateText(text, entry.percentage),
        money(entry.baseAmount),
    )
}

/** The net price per base quantity where that is not one. */
function priceText(text: ViewerText, price: XmlInvoicePrice, money: Money) {
    const base = quantityText(text, price.baseQuantity)
    const perOne = !base || Number(price.baseQuantity?.value) === 1
    return joinedText(
        ` ${text('per', 'per')} `,
        money(price.netPrice),
        perOne ? undefined : base,
    )
}

function allowanceChargeFields(
    text: ViewerText,
    label: string,
    entries: readonly XmlInvoiceAllowanceCharge[],
    money: Money,
) {
    return entries.map((entry) =>
        field(
            label,
            money(entry.amount),
            describedText(entry.reason, entry.reasonCode),
            basisText(text, entry, money),
        ),
    )
}

function lineRow(
    text: ViewerText,
    line: XmlInvoiceLine,
    money: Money,
): InvoiceLineRow {
    const { item, price, tax } = line
    return {
        id: plainText(line.id),
        name: plainText(item?.name),
        quantity: quantityText(text, line.quantity),
        price: priceText(text, price, money),
        vat: taxText(text, tax),
        netAmount: money(line.netAmount),
        details: fields([
            field(
                text('itemDescription', 'Description'),
                plainText(item?.description),
            ),
            field(text('note', 'Note'), plainText(line.note)),
            field(
                text('sellerItemId', "Seller's item ID"),
                plainText(item?.sellerId),
            ),
            field(
                text('buyerItemId', "Buyer's item ID"),
                plainText(item?.buyerId),
            ),
            field(
                text('standardId', 'Standard ID'),
                identifierText(text, item?.standardId),
            ),
            field(
                text('classification', 'Classification'),
                ...(item?.classifications ?? []).map((classification) =>
                    identifierText(
                        text,
                        classification,
                        classification.schemeVersion,
                    ),
                ),
            ),
            field(
                text('originCountry', 'Country of origin'),
                countryText(text, item?.originCountry),
            ),
            field(
                text('attribute', 'Attribute'),
                ...(item?.attributes ?? []).map((attribute) =>
                    joinedText(
                        ': ',
                        plainText(attribute.name),
                        plainText(attribute.value),
                    ),
                ),
            ),
            field(
                text('invoicingPeriod', 'Invoicing period'),
                periodText(text, line.period),
            ),
            field(
                text('orderLine', 'Order line'),
                plainText(line.orderLineReference),
            ),
            field(
                text('accountingReference', 'Accounting reference'),
                plainText(line.buyerAccountingReference),
            ),
            field(
                text('objectId', 'Object identifier'),
                identifierText(text, line.objectId),
            ),
            field(text('grossPrice', 'Gross price'), money(price.grossPrice)),
            field(
                text('priceDiscount', 'Price discount'),
                money(price.discount),
            ),
            field(
                text('exempt', 'VAT exemption'),
                describedText(tax?.exemptionReason, tax?.exemptionReasonCode),
            ),
            ...allowanceChargeFields(
                text,
                text('allowance', 'Allowance'),
                line.allowances,
                money,
            ),
            ...allowanceChargeFields(
                text,
                text('charge', 'Charge'),
                line.charges,
                money,
            ),
        ]),
    }
}

function allowanceChargeRow(
    text: ViewerText,
    kind: string,
    entry: XmlInvoiceAllowanceCharge,
    money: Money,
): InvoiceAllowanceChargeRow {
    return {
        kind,
        reason: describedText(entry.reason, entry.reasonCode),
        basis: basisText(text, entry, money),
        vat: taxText(text, entry.tax),
        amount: money(entry.amount),
    }
}

function meansGroup(
    text: ViewerText,
    means: XmlInvoicePaymentMeans,
    index: number,
    count: number,
) {
    const title = text('paymentMeans', 'Payment means')
    return group(count === 1 ? title : `${title} ${index + 1}`, [
        field(
            text('paymentMeansType', 'Means'),
            codeText(
                means.typeCode,
                text.language.paymentMeansTypes,
                paymentMeans,
            ),
        ),
        field(
            text('paymentInformation', 'Information'),
            plainText(means.information),
        ),
        field(
            text('account', 'Account'),
            accountText(means.creditTransfer?.accountId),
        ),
        field(
            text('accountName', 'Account name'),
            plainText(means.creditTransfer?.accountName),
        ),
        field(text('bic', 'BIC'), plainText(means.creditTransfer?.providerId)),
        field(text('cardNumber', 'Card number'), plainText(means.card?.number)),
        field(
            text('cardHolder', 'Card holder'),
            plainText(means.card?.holderName),
        ),
    ])
}

/**
 * A supporting document with its external address, which stays a text, and
 * the file that it embeds.
 */
function supportingDocument(
    text: ViewerText,
    { id, description, uri, attachment }: XmlInvoiceSupportingDocument,
): InvoiceField | undefined {
    const label = text('supportingDocument', 'Supporting document')
    const entry = field(
        label,
        joinedText(': ', plainText(id), plainText(description)),
        plainText(uri),
        joinedText(
            ', ',
            plainText(attachment?.filename),
            plainText(attachment?.mimeCode),
        ),
    )
    return attachment?.value
        ? {
              label,
              values: [],
              ...entry,
              attachment: {
                  content: attachment.value,
                  name: attachment.filename?.value || id?.value,
                  mimeType: attachment.mimeCode?.value,
              },
          }
        : entry
}

/** The view of an invoice, in the order of its sections. */
export function invoiceViewModel(
    invoice: XmlInvoice,
    text: ViewerText,
): InvoiceViewModel {
    const invoiceCurrency = invoice.currency?.value || undefined
    function money(amount: XmlInvoiceAmount | undefined) {
        return amountText(text, amount, invoiceCurrency)
    }
    const { totals, payment } = invoice
    const means = payment.means
    const syntax = syntaxName(text, invoice.syntax)
    return {
        document: fields([
            field(
                text('invoiceNumber', 'Invoice number'),
                plainText(invoice.number),
            ),
            field(
                text('documentType', 'Document type'),
                codeText(
                    invoice.typeCode,
                    text.language.documentTypes,
                    documentTypes,
                ),
            ),
            field(
                text('issueDate', 'Issue date'),
                dateText(text, invoice.issueDate),
            ),
            field(
                text('invoicingPeriod', 'Invoicing period'),
                periodText(text, invoice.invoicingPeriod),
            ),
            field(
                text('taxPointDate', 'VAT point date'),
                dateText(text, invoice.taxPointDate),
            ),
            field(
                text('taxPointDateCode', 'VAT point date code'),
                plainText(invoice.taxPointDateCode),
            ),
            field(
                text('currency', 'Currency'),
                currencyText(text, invoice.currency),
            ),
            field(
                text('taxCurrency', 'VAT accounting currency'),
                currencyText(text, invoice.taxCurrency),
            ),
            field(
                text('profile', 'Profile'),
                invoice.profile === undefined
                    ? plainText(invoice.specificationId)
                    : {
                          shown: invoice.profile,
                          original: invoice.specificationId?.text.trim() ?? '',
                      },
            ),
            field(
                text('businessProcess', 'Business process'),
                plainText(invoice.businessProcessId),
            ),
            field(text('syntax', 'Syntax'), {
                shown: syntax,
                original: syntax,
            }),
        ]),
        parties: [
            partyGroup(text, text('seller', 'Seller'), invoice.seller),
            partyGroup(text, text('buyer', 'Buyer'), invoice.buyer),
            partyGroup(text, text('payee', 'Payee'), invoice.payee),
            partyGroup(
                text,
                text('taxRepresentative', "Seller's tax representative"),
                invoice.taxRepresentative,
            ),
        ].filter((entry) => entry !== undefined),
        delivery: fields([
            field(
                text('deliverTo', 'Deliver to'),
                plainText(invoice.delivery?.partyName),
            ),
            field(
                text('location', 'Location'),
                identifierText(text, invoice.delivery?.locationId),
            ),
            field(
                text('deliveryDate', 'Delivery date'),
                dateText(text, invoice.delivery?.date),
            ),
            field(
                text('address', 'Address'),
                ...addressLines(text, invoice.delivery?.address),
            ),
        ]),
        references: fields([
            field(
                text('buyerReference', 'Buyer reference'),
                plainText(invoice.buyerReference),
            ),
            field(
                text('project', 'Project'),
                plainText(invoice.projectReference),
            ),
            field(
                text('contract', 'Contract'),
                plainText(invoice.contractReference),
            ),
            field(
                text('purchaseOrder', 'Purchase order'),
                plainText(invoice.purchaseOrderReference),
            ),
            field(
                text('salesOrder', 'Sales order'),
                plainText(invoice.salesOrderReference),
            ),
            field(
                text('receivingAdvice', 'Receiving advice'),
                plainText(invoice.receivingAdviceReference),
            ),
            field(
                text('despatchAdvice', 'Despatch advice'),
                plainText(invoice.despatchAdviceReference),
            ),
            field(
                text('tenderOrLot', 'Tender or lot'),
                plainText(invoice.tenderOrLotReference),
            ),
            field(
                text('invoicedObject', 'Invoiced object'),
                identifierText(text, invoice.invoicedObjectId),
            ),
            field(
                text('accountingReference', 'Accounting reference'),
                plainText(invoice.buyerAccountingReference),
            ),
            field(
                text('precedingInvoice', 'Preceding invoice'),
                ...invoice.precedingInvoices.map((preceding) =>
                    joinedText(
                        ` ${text('dated', 'of')} `,
                        plainText(preceding.number),
                        dateText(text, preceding.issueDate),
                    ),
                ),
            ),
            ...invoice.supportingDocuments.map((entry) =>
                supportingDocument(text, entry),
            ),
        ]),
        lines: invoice.lines.map((line) => lineRow(text, line, money)),
        allowanceCharges: [
            ...invoice.allowances.map((entry) =>
                allowanceChargeRow(
                    text,
                    text('allowance', 'Allowance'),
                    entry,
                    money,
                ),
            ),
            ...invoice.charges.map((entry) =>
                allowanceChargeRow(
                    text,
                    text('charge', 'Charge'),
                    entry,
                    money,
                ),
            ),
        ],
        taxBreakdown: invoice.taxBreakdown.map(({ tax, ...amounts }) => ({
            category: codeText(
                tax?.category,
                text.language.taxCategories,
                taxCategories,
            ),
            exemption: describedText(
                tax?.exemptionReason,
                tax?.exemptionReasonCode,
            ),
            rate: rateText(text, tax?.rate),
            taxableAmount: money(amounts.taxableAmount),
            taxAmount: money(amounts.taxAmount),
        })),
        totals: fields([
            field(
                text('lineNetAmount', 'Sum of line net amounts'),
                money(totals.lineNetAmount),
            ),
            field(
                text('allowanceTotal', 'Allowances'),
                money(totals.allowanceTotal),
            ),
            field(text('chargeTotal', 'Charges'), money(totals.chargeTotal)),
            field(
                text('taxExclusive', 'Total without VAT'),
                money(totals.taxExclusive),
            ),
            field(text('taxTotal', 'VAT'), money(totals.taxTotal)),
            field(
                text('taxInTaxCurrency', 'VAT in accounting currency'),
                money(totals.taxTotalInTaxCurrency),
            ),
            field(
                text('taxInclusive', 'Total with VAT'),
                money(totals.taxInclusive),
            ),
            field(
                text('prepaidAmount', 'Paid in advance'),
                money(totals.prepaidAmount),
            ),
            field(
                text('roundingAmount', 'Rounding'),
                money(totals.roundingAmount),
            ),
            field(
                text('payableAmount', 'Amount due'),
                money(totals.payableAmount),
            ),
        ]),
        payment: fields([
            field(
                text('paymentTerms', 'Payment terms'),
                plainText(invoice.paymentTerms),
            ),
            field(text('dueDate', 'Due date'), dateText(text, invoice.dueDate)),
            field(
                text('paymentReference', 'Payment reference'),
                plainText(payment.remittanceInformation),
            ),
            field(
                text('mandateReference', 'Mandate reference'),
                plainText(payment.directDebit?.mandateReference),
            ),
            field(
                text('creditorId', 'Creditor ID'),
                plainText(payment.directDebit?.creditorId),
            ),
            field(
                text('debitedAccount', 'Debited account'),
                accountText(payment.directDebit?.debitedAccountId),
            ),
        ]),
        paymentMeans: means
            .map((entry, index) => meansGroup(text, entry, index, means.length))
            .filter((entry) => entry !== undefined),
        notes: fields(
            invoice.notes.map((note) => {
                const subject = plainText(note.subjectCode)
                const label = text('note', 'Note')
                return field(
                    subject ? `${label} (${subject.shown})` : label,
                    plainText(note.content),
                )
            }),
        ),
    }
}
