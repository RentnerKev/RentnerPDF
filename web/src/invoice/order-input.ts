// What an invoice and its lines say about the order and other invoices:
// references, periods, the delivery and the identifiers of an item.
import { inputItemScheme } from './codes.ts'
import {
    inputArray,
    inputObject,
    inputText,
    invoiceAddress,
    optionalDate,
    optionalText,
} from './input.ts'
import type {
    InvoiceDelivery,
    InvoiceInput,
    InvoiceLineInput,
    InvoicePeriod,
    InvoicePrecedingInvoice,
    InvoiceStandardId,
    InvoiceType,
} from './Types/invoice.types.ts'
import type { ReportMistake } from './Types/issue.types.ts'

/** The rules that a period without dates and one with a wrong order break. */
const periodRules = {
    invoicingPeriod: ['BR-CO-19', 'BR-29'],
    line: ['BR-CO-20', 'BR-30'],
} as const

export function optionalPeriod(
    value: InvoicePeriod | undefined,
    path: string,
    rules: keyof typeof periodRules,
    report: ReportMistake,
): InvoicePeriod | undefined {
    if (value === undefined) return undefined
    const period = inputObject(value, 'period', path, report)
    if (period === undefined) return undefined
    const start = optionalDate(period.start, `${path}.start`, report)
    const end = optionalDate(period.end, `${path}.end`, report)
    const [emptyRule, orderRule] = periodRules[rules]
    if (start === undefined && end === undefined)
        report(path, 'Specify the start or the end of the period', emptyRule)
    // Calendar dates sort as text; a wrong one is empty and already reported.
    if (start && end && end < start) {
        report(`${path}.end`, 'A period cannot end before it starts', orderRule)
    }
    return Object.freeze({ start, end })
}

function readDelivery(
    value: InvoiceInput['delivery'],
    report: ReportMistake,
): InvoiceDelivery | undefined {
    if (value === undefined) return undefined
    const delivery = inputObject(value, 'delivery', 'delivery', report)
    if (delivery === undefined) return undefined
    const partyName = optionalText(
        delivery.partyName,
        'delivery.partyName',
        report,
    )
    const address = invoiceAddress(delivery.address, 'delivery.address', report)
    return address && Object.freeze({ partyName, address })
}

/** The invoices that this one corrects or credits, or none. */
export function readPrecedingInvoices(
    value: InvoiceInput['precedingInvoices'],
    type: InvoiceType,
    report: ReportMistake,
): readonly InvoicePrecedingInvoice[] {
    const field = 'precedingInvoices'
    const entries = value === undefined ? [] : inputArray(value, field, report)
    if (type === 'corrected-invoice' && entries?.length === 0) {
        report(
            field,
            'A corrected invoice needs the number of the invoice that it corrects',
            'BR-DE-26',
        )
    }
    const invoices: InvoicePrecedingInvoice[] = []
    for (const [index, entry] of (entries ?? []).entries()) {
        const path = `${field}[${index}]`
        const input = inputObject(entry, 'precedingInvoice', path, report)
        if (input === undefined) continue
        const number = inputText(input.number, `${path}.number`, report)
        const issueDate = optionalDate(
            input.issueDate,
            `${path}.issueDate`,
            report,
        )
        invoices.push(Object.freeze({ number, issueDate }))
    }
    return Object.freeze(invoices)
}

/** What the whole invoice refers to, and its period and place of delivery. */
export function readOrder(input: InvoiceInput, report: ReportMistake) {
    function reference(
        field: `${'purchaseOrder' | 'salesOrder' | 'contract' | 'project' | 'despatchAdvice'}Reference`,
    ) {
        return optionalText(input[field], field, report)
    }
    return {
        purchaseOrderReference: reference('purchaseOrderReference'),
        salesOrderReference: reference('salesOrderReference'),
        contractReference: reference('contractReference'),
        projectReference: reference('projectReference'),
        despatchAdviceReference: reference('despatchAdviceReference'),
        invoicingPeriod: optionalPeriod(
            input.invoicingPeriod,
            'invoicingPeriod',
            'invoicingPeriod',
            report,
        ),
        delivery: readDelivery(input.delivery, report),
    }
}

function standardId(
    value: InvoiceLineInput['standardId'],
    path: string,
    report: ReportMistake,
): InvoiceStandardId | undefined {
    if (value === undefined) return undefined
    const input = inputObject(value, 'standardId', path, report)
    if (input === undefined) return undefined
    return Object.freeze({
        id: inputText(input.id, `${path}.id`, report),
        scheme: inputItemScheme(input.scheme, `${path}.scheme`, report),
    })
}

/** What the line at `path` says about its item, besides the name. */
export function readItemDetails(
    input: InvoiceLineInput,
    path: string,
    report: ReportMistake,
) {
    return {
        description: optionalText(
            input.description,
            `${path}.description`,
            report,
        ),
        sellerItemId: optionalText(
            input.sellerItemId,
            `${path}.sellerItemId`,
            report,
        ),
        buyerItemId: optionalText(
            input.buyerItemId,
            `${path}.buyerItemId`,
            report,
        ),
        standardId: standardId(input.standardId, `${path}.standardId`, report),
        period: optionalPeriod(input.period, `${path}.period`, 'line', report),
    }
}
