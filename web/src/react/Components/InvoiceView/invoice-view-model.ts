// The sections of the invoice view from the model of readXmlInvoice(). Each
// one keeps to what the invoice contains.
import type {
    XmlInvoice,
    XmlInvoiceAmount,
    XmlInvoicePaymentMeans,
    XmlInvoiceSupportingDocument,
} from '../../../invoice/Types/xml-invoice.types.ts'
import type { ViewerText } from '../PdfViewer/Types/viewer-language.types.ts'
import {
    documentTypes,
    paymentMeans,
    syntaxName,
    taxCategories,
} from './invoice-codes.ts'
import { field, fields, group } from './invoice-fields.ts'
import { allowanceChargeRow, lineRow } from './invoice-line-rows.ts'
import { addressLines, partyGroup } from './invoice-party-fields.ts'
import {
    accountText,
    amountText,
    codeText,
    currencyText,
    dateText,
    describedText,
    identifierText,
    joinedText,
    periodText,
    plainText,
    rateText,
} from './invoice-text.ts'
import type {
    InvoiceField,
    InvoiceSectionKey,
    InvoiceViewModel,
} from './Types/invoice-view.types.ts'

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
