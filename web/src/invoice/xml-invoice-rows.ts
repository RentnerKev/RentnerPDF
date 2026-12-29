// What the invoice components show of an invoice XML: the rows that
// `InvoiceParty`, `InvoiceLines`, `InvoiceTotals`, `InvoicePaymentTerms`,
// `InvoiceNotes`, `InvoiceAmount` and `InvoiceDate` render, with the labels
// of `invoiceLabels()`. A value of the XML has a line of its own or a labelled
// one, as the components show the invoices of `createInvoice()`.
import { isIban } from './format.ts'
import type { InvoiceLabels } from './labels.ts'
import type { InvoiceTotals } from './Types/invoice.types.ts'
import type {
    InvoiceRows,
    InvoiceTotalRow,
} from './Types/presentation.types.ts'
import type {
    XmlInvoice,
    XmlInvoiceAmount,
    XmlInvoiceParty,
    XmlInvoicePaymentMeans,
    XmlInvoiceTaxSubtotal,
} from './Types/xml-invoice.types.ts'
import type { XmlInvoiceText } from './Types/xml-invoice-view.types.ts'
import { addressLines } from './xml-invoice-details.ts'
import { codeName, joined, present } from './xml-invoice-text.ts'

/** `label: value`, or undefined without a value. */
function labelled(label: string, value: string | undefined) {
    return value === undefined ? undefined : `${label}: ${value}`
}

function partyRows(
    title: string,
    party: XmlInvoiceParty | undefined,
    extra: readonly (string | undefined)[],
    text: XmlInvoiceText,
    labels: InvoiceLabels,
    locale: string,
): readonly string[] {
    const lines = present([
        text.plain(party?.name),
        labelled(labels.tradingName, text.plain(party?.tradingName)),
        ...addressLines(party?.address, text, locale),
        labelled(labels.vatId, text.plain(party?.vatId)),
        labelled(
            labels.taxRegistrationId,
            text.plain(party?.taxRegistrationId),
        ),
        labelled(
            labels.legalRegistrationId,
            text.identifier(party?.legalRegistrationId),
        ),
        labelled(
            labels.legalInformation,
            text.plain(party?.additionalLegalInformation),
        ),
        ...(party?.ids ?? []).map((id) =>
            labelled(labels.identifier, text.identifier(id)),
        ),
        labelled(
            labels.electronicAddress,
            text.identifier(party?.electronicAddress),
        ),
        text.plain(party?.contact?.name),
        text.plain(party?.contact?.telephone),
        text.plain(party?.contact?.email),
        ...extra,
    ])
    return lines.length === 0 ? [] : [title, ...lines]
}

/** The VAT of a breakdown with its taxable amount, such as `VAT 19% on €245.00`. */
function breakdownRow(
    subtotal: XmlInvoiceTaxSubtotal,
    text: XmlInvoiceText,
    labels: InvoiceLabels,
): InvoiceTotalRow | undefined {
    const amount = text.money(subtotal.taxAmount)
    const taxable = text.money(subtotal.taxableAmount)
    if (amount === undefined && taxable === undefined) return undefined
    const vat = text.tax(subtotal.tax)
    const category = text.plain(subtotal.tax?.category)
    const name =
        category === 'S' || category === undefined
            ? joined(' ', labels.tax, vat)
            : vat
    return {
        label:
            joined(
                ' ',
                name ?? labels.tax,
                taxable === undefined
                    ? undefined
                    : `${labels.taxBasis} ${taxable}`,
            ) ?? labels.tax,
        amount: amount ?? '',
    }
}

function meansRows(
    means: XmlInvoicePaymentMeans,
    text: XmlInvoiceText,
    labels: InvoiceLabels,
): readonly (string | undefined)[] {
    const account = text.account(means.creditTransfer?.accountId)
    const iban = isIban(text.plain(means.creditTransfer?.accountId) ?? '')
    return [
        labelled(
            labels.paymentMeans,
            text.code(means.typeCode, labels.paymentMeansTypes),
        ),
        labelled(labels.paymentInformation, text.plain(means.information)),
        labelled(
            labels.accountName,
            text.plain(means.creditTransfer?.accountName),
        ),
        labelled(iban ? 'IBAN' : labels.account, account),
        labelled('BIC', text.plain(means.creditTransfer?.providerId)),
        labelled(labels.cardNumber, text.plain(means.card?.number)),
        labelled(labels.cardHolder, text.plain(means.card?.holderName)),
    ]
}

/** The notes of the XML and those that the VAT breakdown implies. */
function noteRows(
    invoice: XmlInvoice,
    text: XmlInvoiceText,
    labels: InvoiceLabels,
): readonly string[] {
    const notes = new Set<string>()
    for (const note of invoice.notes) {
        const content = text.plain(note.content)
        const subject = text.plain(note.subjectCode)
        if (content === undefined) continue
        notes.add(
            subject === undefined
                ? content
                : `${labels.note} (${subject}): ${content}`,
        )
    }
    for (const { tax } of invoice.taxBreakdown) {
        const reason = text.described(
            tax?.exemptionReason,
            tax?.exemptionReasonCode,
        )
        const known = codeName(
            labels.taxReasons,
            text.plain(tax?.category) ?? '',
        )
        if (known !== undefined) {
            notes.add(known)
            if (reason !== undefined) notes.add(reason)
        } else if (reason !== undefined) {
            notes.add(`${labels.exempt}: ${reason}`)
        }
    }
    return [...notes]
}

/** The rows of the invoice components for `invoice`. */
export function xmlInvoiceRows(
    invoice: XmlInvoice,
    text: XmlInvoiceText,
    labels: InvoiceLabels,
    locale: string,
): InvoiceRows {
    const { totals, payment } = invoice
    function total(label: string, amount: XmlInvoiceAmount | undefined) {
        const shown = text.money(amount)
        return shown === undefined ? undefined : { label, amount: shown }
    }
    const amounts: Partial<Record<keyof InvoiceTotals, string>> = {}
    for (const key of [
        'lineNetAmount',
        'allowanceTotal',
        'chargeTotal',
        'taxExclusive',
        'taxTotal',
        'taxInclusive',
        'prepaidAmount',
        'payableAmount',
    ] as const) {
        const shown = text.money(totals[key])
        if (shown !== undefined) amounts[key] = shown
    }
    const issueDate = text.date(invoice.issueDate)
    const deliveryDate = text.date(invoice.delivery?.date)
    const dueDate = text.date(invoice.dueDate)
    return {
        seller: partyRows(
            labels.seller,
            invoice.seller,
            [],
            text,
            labels,
            locale,
        ),
        buyer: partyRows(
            labels.buyer,
            invoice.buyer,
            [
                labelled(
                    labels.buyerReference,
                    text.plain(invoice.buyerReference),
                ),
            ],
            text,
            labels,
            locale,
        ),
        lines: invoice.lines.map((line) => ({
            id: text.plain(line.id) ?? '',
            name: text.plain(line.item?.name) ?? '',
            quantity: text.quantity(line.quantity) ?? '',
            unitPrice: text.price(line.price) ?? '',
            tax: text.tax(line.tax) ?? '',
            netAmount: text.money(line.netAmount) ?? '',
        })),
        totals: [
            total(labels.lineNetAmount, totals.lineNetAmount),
            total(labels.allowanceTotal, totals.allowanceTotal),
            total(labels.chargeTotal, totals.chargeTotal),
            total(labels.taxExclusive, totals.taxExclusive),
            ...invoice.taxBreakdown.map((subtotal) =>
                breakdownRow(subtotal, text, labels),
            ),
            total(labels.taxTotal, totals.taxTotal),
            total(labels.taxInTaxCurrency, totals.taxTotalInTaxCurrency),
            total(labels.taxInclusive, totals.taxInclusive),
            total(labels.prepaidAmount, totals.prepaidAmount),
            total(labels.roundingAmount, totals.roundingAmount),
            total(labels.payableAmount, totals.payableAmount),
        ].filter((row) => row !== undefined),
        payment: present([
            text.plain(invoice.paymentTerms),
            labelled(labels.dueDate, dueDate),
            labelled(
                labels.paymentReference,
                text.plain(payment.remittanceInformation),
            ),
            ...payment.means.flatMap((means) => meansRows(means, text, labels)),
            labelled(
                labels.mandateReference,
                text.plain(payment.directDebit?.mandateReference),
            ),
            labelled(
                labels.creditorId,
                text.plain(payment.directDebit?.creditorId),
            ),
            labelled(
                labels.debitedAccount,
                text.account(payment.directDebit?.debitedAccountId),
            ),
        ]),
        notes: noteRows(invoice, text, labels),
        amounts,
        dates: {
            ...(issueDate === undefined ? {} : { issueDate }),
            ...(deliveryDate === undefined ? {} : { deliveryDate }),
            ...(dueDate === undefined ? {} : { dueDate }),
        },
    }
}
