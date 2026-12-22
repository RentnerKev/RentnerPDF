// The sections of the invoice view from the model of readXmlInvoice(). Each
// one keeps to what the invoice contains.
import type {
    XmlInvoice,
    XmlInvoiceAddress,
    XmlInvoiceAllowanceCharge,
    XmlInvoiceLine,
    XmlInvoiceParty,
    XmlInvoicePaymentMeans,
    XmlInvoicePrice,
    XmlInvoiceSupportingDocument,
    XmlInvoiceTax,
} from '../../../invoice/Types/xml-invoice.ts'
import { documentTypes, paymentMeans, taxCategories } from './invoice-codes.ts'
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
    InvoiceText,
    InvoiceViewModel,
} from './Types/invoice-view.ts'

type Money = (
    amount: Parameters<typeof amountText>[0],
) => InvoiceText | undefined

/** A field with the values that exist, or undefined without any. */
const field = (
    label: string,
    ...values: readonly (InvoiceText | undefined)[]
): InvoiceField | undefined => {
    const present = values.filter((value) => value !== undefined)
    return present.length === 0 ? undefined : { label, values: present }
}

const fields = (
    list: readonly (InvoiceField | undefined)[],
): readonly InvoiceField[] => list.filter((entry) => entry !== undefined)

const group = (
    title: string,
    list: readonly (InvoiceField | undefined)[],
): InvoiceFieldGroup | undefined => {
    const present = fields(list)
    return present.length === 0 ? undefined : { title, fields: present }
}

/** The names of the syntaxes of EN 16931. */
export const syntaxNames: Readonly<Record<XmlInvoice['syntax'], string>> = {
    cii: 'Cross Industry Invoice (CII)',
    'ubl-invoice': 'UBL invoice',
    'ubl-credit-note': 'UBL credit note',
}

/** The lines of an address, the country with its name. */
const addressLines = (address: XmlInvoiceAddress | undefined) => [
    plainText(address?.line1),
    plainText(address?.line2),
    plainText(address?.line3),
    joinedText(' ', plainText(address?.postalCode), plainText(address?.city)),
    plainText(address?.subdivision),
    countryText(address?.countryCode),
]

const partyGroup = (title: string, party: XmlInvoiceParty | undefined) =>
    group(title, [
        field('Name', plainText(party?.name)),
        field('Trading name', plainText(party?.tradingName)),
        field('Address', ...addressLines(party?.address)),
        field(
            'Identifier',
            ...(party?.ids ?? []).map((id) => identifierText(id)),
        ),
        field('VAT ID', plainText(party?.vatId)),
        field('Tax number', plainText(party?.taxRegistrationId)),
        field('Legal registration', identifierText(party?.legalRegistrationId)),
        field(
            'Legal information',
            plainText(party?.additionalLegalInformation),
        ),
        field('Electronic address', identifierText(party?.electronicAddress)),
        field(
            'Contact',
            plainText(party?.contact?.name),
            plainText(party?.contact?.telephone),
            plainText(party?.contact?.email),
        ),
    ])

/**
 * The VAT category code and rate, such as `S 19%`. The VAT breakdown names
 * the categories.
 */
const taxText = (tax: XmlInvoiceTax | undefined) =>
    joinedText(' ', plainText(tax?.category), rateText(tax?.rate))

/** A percentage of a base amount. */
const basisText = (entry: XmlInvoiceAllowanceCharge, money: Money) =>
    joinedText(' of ', rateText(entry.percentage), money(entry.baseAmount))

/** The net price per base quantity where that is not one. */
const priceText = (price: XmlInvoicePrice, money: Money) => {
    const base = quantityText(price.baseQuantity)
    const perOne = !base || Number(price.baseQuantity?.value) === 1
    return joinedText(' per ', money(price.netPrice), perOne ? undefined : base)
}

const allowanceChargeFields = (
    label: 'Allowance' | 'Charge',
    entries: readonly XmlInvoiceAllowanceCharge[],
    money: Money,
) =>
    entries.map((entry) =>
        field(
            label,
            money(entry.amount),
            describedText(entry.reason, entry.reasonCode),
            basisText(entry, money),
        ),
    )

const lineRow = (line: XmlInvoiceLine, money: Money): InvoiceLineRow => {
    const { item, price, tax } = line
    return {
        id: plainText(line.id),
        name: plainText(item?.name),
        quantity: quantityText(line.quantity),
        price: priceText(price, money),
        vat: taxText(tax),
        netAmount: money(line.netAmount),
        details: fields([
            field('Description', plainText(item?.description)),
            field('Note', plainText(line.note)),
            field("Seller's item ID", plainText(item?.sellerId)),
            field("Buyer's item ID", plainText(item?.buyerId)),
            field('Standard ID', identifierText(item?.standardId)),
            field(
                'Classification',
                ...(item?.classifications ?? []).map((classification) =>
                    identifierText(
                        classification,
                        classification.schemeVersion,
                    ),
                ),
            ),
            field('Country of origin', countryText(item?.originCountry)),
            field(
                'Attribute',
                ...(item?.attributes ?? []).map((attribute) =>
                    joinedText(
                        ': ',
                        plainText(attribute.name),
                        plainText(attribute.value),
                    ),
                ),
            ),
            field('Invoicing period', periodText(line.period)),
            field('Order line', plainText(line.orderLineReference)),
            field(
                'Accounting reference',
                plainText(line.buyerAccountingReference),
            ),
            field('Object identifier', identifierText(line.objectId)),
            field('Gross price', money(price.grossPrice)),
            field('Price discount', money(price.discount)),
            field(
                'VAT exemption',
                describedText(tax?.exemptionReason, tax?.exemptionReasonCode),
            ),
            ...allowanceChargeFields('Allowance', line.allowances, money),
            ...allowanceChargeFields('Charge', line.charges, money),
        ]),
    }
}

const allowanceChargeRow = (
    kind: InvoiceAllowanceChargeRow['kind'],
    entry: XmlInvoiceAllowanceCharge,
    money: Money,
): InvoiceAllowanceChargeRow => ({
    kind,
    reason: describedText(entry.reason, entry.reasonCode),
    basis: basisText(entry, money),
    vat: taxText(entry.tax),
    amount: money(entry.amount),
})

const meansGroup = (
    means: XmlInvoicePaymentMeans,
    index: number,
    count: number,
) =>
    group(count === 1 ? 'Payment means' : `Payment means ${index + 1}`, [
        field('Means', codeText(means.typeCode, paymentMeans)),
        field('Information', plainText(means.information)),
        field('Account', accountText(means.creditTransfer?.accountId)),
        field('Account name', plainText(means.creditTransfer?.accountName)),
        field('BIC', plainText(means.creditTransfer?.providerId)),
        field('Card number', plainText(means.card?.number)),
        field('Card holder', plainText(means.card?.holderName)),
    ])

/**
 * A supporting document with its external address, which stays a text, and
 * the file that it embeds.
 */
const supportingDocument = ({
    id,
    description,
    uri,
    attachment,
}: XmlInvoiceSupportingDocument): InvoiceField | undefined => {
    const label = 'Supporting document'
    const text = field(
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
              ...text,
              attachment: {
                  content: attachment.value,
                  name: attachment.filename?.value || id?.value,
                  mimeType: attachment.mimeCode?.value,
              },
          }
        : text
}

/** The view of an invoice, in the order of its sections. */
export function invoiceViewModel(invoice: XmlInvoice): InvoiceViewModel {
    const invoiceCurrency = invoice.currency?.value || undefined
    const money: Money = (amount) => amountText(amount, invoiceCurrency)
    const { totals, payment } = invoice
    const means = payment.means
    return {
        document: fields([
            field('Invoice number', plainText(invoice.number)),
            field('Document type', codeText(invoice.typeCode, documentTypes)),
            field('Issue date', dateText(invoice.issueDate)),
            field('Invoicing period', periodText(invoice.invoicingPeriod)),
            field('VAT point date', dateText(invoice.taxPointDate)),
            field('VAT point date code', plainText(invoice.taxPointDateCode)),
            field('Currency', currencyText(invoice.currency)),
            field('VAT accounting currency', currencyText(invoice.taxCurrency)),
            field(
                'Profile',
                invoice.profile === undefined
                    ? plainText(invoice.specificationId)
                    : {
                          shown: invoice.profile,
                          original: invoice.specificationId?.text.trim() ?? '',
                      },
            ),
            field('Business process', plainText(invoice.businessProcessId)),
            field('Syntax', {
                shown: syntaxNames[invoice.syntax],
                original: syntaxNames[invoice.syntax],
            }),
        ]),
        parties: [
            partyGroup('Seller', invoice.seller),
            partyGroup('Buyer', invoice.buyer),
            partyGroup('Payee', invoice.payee),
            partyGroup(
                "Seller's tax representative",
                invoice.taxRepresentative,
            ),
        ].filter((entry) => entry !== undefined),
        delivery: fields([
            field('Deliver to', plainText(invoice.delivery?.partyName)),
            field('Location', identifierText(invoice.delivery?.locationId)),
            field('Delivery date', dateText(invoice.delivery?.date)),
            field('Address', ...addressLines(invoice.delivery?.address)),
        ]),
        references: fields([
            field('Buyer reference', plainText(invoice.buyerReference)),
            field('Project', plainText(invoice.projectReference)),
            field('Contract', plainText(invoice.contractReference)),
            field('Purchase order', plainText(invoice.purchaseOrderReference)),
            field('Sales order', plainText(invoice.salesOrderReference)),
            field(
                'Receiving advice',
                plainText(invoice.receivingAdviceReference),
            ),
            field(
                'Despatch advice',
                plainText(invoice.despatchAdviceReference),
            ),
            field('Tender or lot', plainText(invoice.tenderOrLotReference)),
            field('Invoiced object', identifierText(invoice.invoicedObjectId)),
            field(
                'Accounting reference',
                plainText(invoice.buyerAccountingReference),
            ),
            field(
                'Preceding invoice',
                ...invoice.precedingInvoices.map((preceding) =>
                    joinedText(
                        ' of ',
                        plainText(preceding.number),
                        dateText(preceding.issueDate),
                    ),
                ),
            ),
            ...invoice.supportingDocuments.map(supportingDocument),
        ]),
        lines: invoice.lines.map((line) => lineRow(line, money)),
        allowanceCharges: [
            ...invoice.allowances.map((entry) =>
                allowanceChargeRow('Allowance', entry, money),
            ),
            ...invoice.charges.map((entry) =>
                allowanceChargeRow('Charge', entry, money),
            ),
        ],
        taxBreakdown: invoice.taxBreakdown.map(({ tax, ...amounts }) => ({
            category: codeText(tax?.category, taxCategories),
            exemption: describedText(
                tax?.exemptionReason,
                tax?.exemptionReasonCode,
            ),
            rate: rateText(tax?.rate),
            taxableAmount: money(amounts.taxableAmount),
            taxAmount: money(amounts.taxAmount),
        })),
        totals: fields([
            field('Sum of line net amounts', money(totals.lineNetAmount)),
            field('Allowances', money(totals.allowanceTotal)),
            field('Charges', money(totals.chargeTotal)),
            field('Total without VAT', money(totals.taxExclusive)),
            field('VAT', money(totals.taxTotal)),
            field(
                'VAT in accounting currency',
                money(totals.taxTotalInTaxCurrency),
            ),
            field('Total with VAT', money(totals.taxInclusive)),
            field('Paid in advance', money(totals.prepaidAmount)),
            field('Rounding', money(totals.roundingAmount)),
            field('Amount due', money(totals.payableAmount)),
        ]),
        payment: fields([
            field('Payment terms', plainText(invoice.paymentTerms)),
            field('Due date', dateText(invoice.dueDate)),
            field(
                'Payment reference',
                plainText(payment.remittanceInformation),
            ),
            field(
                'Mandate reference',
                plainText(payment.directDebit?.mandateReference),
            ),
            field('Creditor ID', plainText(payment.directDebit?.creditorId)),
            field(
                'Debited account',
                accountText(payment.directDebit?.debitedAccountId),
            ),
        ]),
        paymentMeans: means
            .map((entry, index) => meansGroup(entry, index, means.length))
            .filter((entry) => entry !== undefined),
        notes: fields(
            invoice.notes.map((note) => {
                const subject = plainText(note.subjectCode)
                return field(
                    subject ? `Note (${subject.shown})` : 'Note',
                    plainText(note.content),
                )
            }),
        ),
    }
}
