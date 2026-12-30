// The plain data of a received invoice: the values of the XML without their
// positions, under the names that createInvoice() uses.
import { creditNoteTypes } from './credit-note-types.ts'
import type {
    ReceivedInvoice,
    ReceivedInvoiceAddress,
    ReceivedInvoiceAllowance,
    ReceivedInvoiceId,
    ReceivedInvoiceLine,
    ReceivedInvoiceLineAllowance,
    ReceivedInvoiceParty,
    ReceivedInvoicePayment,
    ReceivedInvoicePeriod,
    ReceivedInvoiceTax,
} from './Types/received-invoice.types.ts'
import type {
    XmlInvoice,
    XmlInvoiceAddress,
    XmlInvoiceAllowanceCharge,
    XmlInvoiceIdentifier,
    XmlInvoiceLine,
    XmlInvoiceParty,
    XmlInvoicePayment,
    XmlInvoicePeriod,
    XmlInvoiceTax,
    XmlInvoiceValue,
} from './Types/xml-invoice.types.ts'

/** The text of a value. An empty element says as little as a missing one. */
function text(value: XmlInvoiceValue | undefined): string | undefined {
    return value?.value === '' ? undefined : value?.value
}

function identifier(
    value: XmlInvoiceIdentifier | undefined,
): ReceivedInvoiceId | undefined {
    const id = text(value)
    return id === undefined ? undefined : { id, scheme: text(value?.scheme) }
}

function address(value: XmlInvoiceAddress | undefined): ReceivedInvoiceAddress {
    return {
        line1: text(value?.line1),
        line2: text(value?.line2),
        line3: text(value?.line3),
        city: text(value?.city),
        postalCode: text(value?.postalCode),
        countryCode: text(value?.countryCode),
    }
}

function party(value: XmlInvoiceParty | undefined): ReceivedInvoiceParty {
    const contact = value?.contact
    return {
        id: text(value?.ids[0]),
        name: text(value?.name),
        address: address(value?.address),
        vatId: text(value?.vatId),
        taxRegistrationId: text(value?.taxRegistrationId),
        legalRegistrationId: text(value?.legalRegistrationId),
        electronicAddress: identifier(value?.electronicAddress),
        contact: contact && {
            name: text(contact.name),
            telephone: text(contact.telephone),
            email: text(contact.email),
        },
    }
}

function period(
    value: XmlInvoicePeriod | undefined,
): ReceivedInvoicePeriod | undefined {
    return value && { start: text(value.start), end: text(value.end) }
}

function tax(value: XmlInvoiceTax | undefined): ReceivedInvoiceTax {
    return { category: text(value?.category), rate: text(value?.rate) }
}

function lineAllowance(
    value: XmlInvoiceAllowanceCharge,
): ReceivedInvoiceLineAllowance {
    return {
        amount: text(value.amount),
        percentage: text(value.percentage),
        baseAmount: text(value.baseAmount),
        reason: text(value.reason),
        reasonCode: text(value.reasonCode),
    }
}

function allowance(value: XmlInvoiceAllowanceCharge): ReceivedInvoiceAllowance {
    return { ...lineAllowance(value), tax: tax(value.tax) }
}

/** Whether a decimal is exactly 1, which a number cannot tell. */
function isOne(decimal: string | undefined): boolean {
    return decimal !== undefined && /^\+?0*1(?:\.0*)?$/.test(decimal)
}

function line(value: XmlInvoiceLine): ReceivedInvoiceLine {
    const { item, price, quantity } = value
    const baseQuantity = text(price.baseQuantity)
    return {
        id: text(value.id),
        name: text(item?.name),
        description: text(item?.description),
        sellerItemId: text(item?.sellerId),
        buyerItemId: text(item?.buyerId),
        standardId: identifier(item?.standardId),
        period: period(value.period),
        quantity: text(quantity),
        unitCode: text(quantity?.unitCode),
        unitPrice: text(price.netPrice),
        priceBaseQuantity: isOne(baseQuantity) ? undefined : baseQuantity,
        charges: value.charges.map(lineAllowance),
        allowances: value.allowances.map(lineAllowance),
        netAmount: text(value.netAmount),
        tax: tax(value.tax),
    }
}

function payment({
    means,
    remittanceInformation,
    directDebit,
}: XmlInvoicePayment): ReceivedInvoicePayment | undefined {
    const account = means.find(({ creditTransfer }) => creditTransfer)
    const first = account ?? means[0]
    const reference = text(remittanceInformation)
    if (!first && !directDebit && reference === undefined) return undefined
    const transfer = account?.creditTransfer
    return {
        meansCode: text(first?.typeCode),
        iban: text(transfer?.accountId),
        accountName: text(transfer?.accountName),
        bic: text(transfer?.providerId),
        reference,
        mandateReference: text(directDebit?.mandateReference),
        creditorId: text(directDebit?.creditorId),
        debitedIban: text(directDebit?.debitedAccountId),
    }
}

function typeOf({ syntax, typeCode }: XmlInvoice): ReceivedInvoice['type'] {
    const code = text(typeCode)
    if (syntax === 'ubl-credit-note') return 'credit-note'
    if (code === undefined) return undefined
    if (code === '384') return 'corrected-invoice'
    return creditNoteTypes.has(code) ? 'credit-note' : 'invoice'
}

/** The data of `invoice` without its positions. */
export function receivedInvoice(invoice: XmlInvoice): ReceivedInvoice {
    const { delivery, totals } = invoice
    const partyName = text(delivery?.partyName)
    return {
        number: text(invoice.number),
        issueDate: text(invoice.issueDate),
        dueDate: text(invoice.dueDate),
        deliveryDate: text(delivery?.date),
        delivery:
            partyName === undefined && delivery?.address === undefined
                ? undefined
                : { partyName, address: address(delivery?.address) },
        invoicingPeriod: period(invoice.invoicingPeriod),
        currency: text(invoice.currency),
        type: typeOf(invoice),
        typeCode: text(invoice.typeCode),
        profile: invoice.profile,
        precedingInvoices: invoice.precedingInvoices.map((preceding) => ({
            number: text(preceding.number),
            issueDate: text(preceding.issueDate),
        })),
        seller: party(invoice.seller),
        buyer: party(invoice.buyer),
        payee: invoice.payee && party(invoice.payee),
        buyerReference: text(invoice.buyerReference),
        purchaseOrderReference: text(invoice.purchaseOrderReference),
        salesOrderReference: text(invoice.salesOrderReference),
        contractReference: text(invoice.contractReference),
        projectReference: text(invoice.projectReference),
        despatchAdviceReference: text(invoice.despatchAdviceReference),
        lines: invoice.lines.map(line),
        charges: invoice.charges.map(allowance),
        allowances: invoice.allowances.map(allowance),
        payment: payment(invoice.payment),
        paymentTerms: text(invoice.paymentTerms),
        notes: invoice.notes
            .map(({ content }) => text(content))
            .filter((note) => note !== undefined),
        taxBreakdown: invoice.taxBreakdown.map((subtotal) => ({
            tax: {
                ...tax(subtotal.tax),
                exemptionReason: text(subtotal.tax?.exemptionReason),
                exemptionReasonCode: text(subtotal.tax?.exemptionReasonCode),
            },
            taxableAmount: text(subtotal.taxableAmount),
            taxAmount: text(subtotal.taxAmount),
        })),
        totals: {
            lineNetAmount: text(totals.lineNetAmount),
            allowanceTotal: text(totals.allowanceTotal),
            chargeTotal: text(totals.chargeTotal),
            taxExclusive: text(totals.taxExclusive),
            taxTotal: text(totals.taxTotal),
            taxInclusive: text(totals.taxInclusive),
            prepaidAmount: text(totals.prepaidAmount),
            roundingAmount: text(totals.roundingAmount),
            payableAmount: text(totals.payableAmount),
        },
    }
}
