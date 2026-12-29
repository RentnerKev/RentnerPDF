import type { DocumentAttributes } from '../components/Types/props.types.ts'
import { inputCurrency } from './codes.ts'
import { decimalAmount } from './decimal.ts'
import { invoiceDocumentAttributes } from './document-attributes.ts'
import { invoiceDocument } from './document-symbol.ts'
import {
    inputArray,
    inputDate,
    inputObject,
    inputText,
    invoiceParty,
    invoicePayment,
    optionalDate,
    optionalText,
} from './input.ts'
import { expected, inputRule, invoiceErrors } from './issues.ts'
import { readAllowances, readLines } from './lines.ts'
import { registerInvoice } from './profile-cache.ts'
import { defaultTax, taxBreakdown } from './tax.ts'
import type { InvoiceXmlCheck } from './Types/generated-xml.types.ts'
import type {
    Invoice,
    InvoiceInput,
    InvoiceIssue,
    InvoiceProfile,
} from './Types/invoice.types.ts'
import type { ReportMistake } from './Types/issue.types.ts'
import type { PreparedInvoiceDocument } from './Types/presentation.types.ts'
import type { TaxGroups } from './Types/tax.types.ts'

/**
 * The document method of every invoice. One shared function keeps equal
 * invoices equal for `sameDocument`, so `usePdf` does not render them again.
 */
function documentAttributes(
    this: Invoice,
    attributes: DocumentAttributes,
    profile: InvoiceProfile,
    sync = true,
    validate?: InvoiceXmlCheck['validate'],
    signal?: AbortSignal,
): PreparedInvoiceDocument {
    return invoiceDocumentAttributes(this, attributes, profile, {
        sync,
        validate,
        signal,
    })
}

/** The amounts of the lines and allowances with their VAT and the totals. */
function readAmounts(input: InvoiceInput, report: ReportMistake) {
    const invoiceTax = defaultTax(input.tax, report)
    const groups: TaxGroups = new Map()
    const context = { invoiceTax, groups, report }
    const lines = readLines(input.lines, context)
    const linesComplete = lines.items.length === input.lines?.length
    const allowances = readAllowances(input.allowances, linesComplete, context)
    const { taxTotal, subtotals } = taxBreakdown(groups)
    const taxExclusive = lines.cents - allowances.cents
    const taxInclusive = decimalAmount(taxExclusive + taxTotal)
    return {
        tax: invoiceTax.read?.tax,
        lines: lines.items,
        allowances: allowances.items,
        taxBreakdown: subtotals,
        totals: Object.freeze({
            lineNetAmount: decimalAmount(lines.cents),
            allowanceTotal: decimalAmount(allowances.cents),
            taxExclusive: decimalAmount(taxExclusive),
            taxTotal: decimalAmount(taxTotal),
            taxInclusive,
            payableAmount: taxInclusive,
        }),
    }
}

function readNotes(
    value: InvoiceInput['notes'],
    report: ReportMistake,
): readonly string[] {
    const notes = value === undefined ? [] : inputArray(value, 'notes', report)
    return Object.freeze(
        (notes ?? []).map((note, index) =>
            inputText(note, `notes[${index}]`, report),
        ),
    )
}

/**
 * The invoice of an input. Reports every mistake; after one, the result has
 * placeholders or is undefined and must not be used.
 */
function readInvoice(
    source: InvoiceInput,
    report: ReportMistake,
): Invoice | undefined {
    const input = inputObject(source, 'invoice', 'invoice', report)
    if (input === undefined) return undefined
    const number = inputText(input.number, 'number', report)
    const issueDate = inputDate(input.issueDate, 'issueDate', report)
    const dueDate = optionalDate(input.dueDate, 'dueDate', report)
    const deliveryDate = optionalDate(
        input.deliveryDate,
        'deliveryDate',
        report,
    )
    const currency = inputCurrency(input.currency, 'currency', report)
    const { type = 'invoice' } = input
    if (type !== 'invoice' && type !== 'credit-note')
        report('type', expected('"invoice" or "credit-note"', type))
    const seller = invoiceParty(input.seller, 'seller', report)
    const buyer = invoiceParty(input.buyer, 'buyer', report)
    const payment = invoicePayment(input.payment, report)
    const amounts = readAmounts(input, report)
    const buyerReference = optionalText(
        input.buyerReference,
        'buyerReference',
        report,
    )
    const paymentTerms = optionalText(
        input.paymentTerms,
        'paymentTerms',
        report,
    )
    const notes = readNotes(input.notes, report)
    if (seller === undefined || buyer === undefined) return undefined
    return {
        [invoiceDocument]: documentAttributes,
        number,
        issueDate,
        dueDate,
        deliveryDate,
        currency,
        type,
        seller,
        buyer,
        buyerReference,
        payment,
        paymentTerms,
        notes,
        ...amounts,
    }
}

/**
 * @experimental Creates an immutable invoice. Line and VAT amounts are
 * rounded to two decimal places once and shared by every output.
 *
 * Wrong values and unknown fields throw one `INVOICE_INVALID` error that
 * names each of them with its path; `details.issues` lists them as JSON.
 */
export function createInvoice(source: InvoiceInput): Invoice {
    const issues: InvoiceIssue[] = []
    const invoice = readInvoice(source, (path, message, rule = inputRule) => {
        issues.push({ rule, path, message })
    })
    if (invoice === undefined || issues.length > 0) throw invoiceErrors(issues)
    Object.defineProperty(invoice, invoiceDocument, { enumerable: false })
    Object.freeze(invoice)
    registerInvoice(invoice)
    return invoice
}
