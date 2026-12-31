import type { DocumentAttributes } from '../components/Types/props.types.ts'
import { readAllowances } from './allowances.ts'
import { inputCurrency, invoiceTypeCodes } from './codes.ts'
import { decimalAmount, readCents } from './decimal.ts'
import { invoiceDocumentAttributes } from './document-attributes.ts'
import { invoiceDocument } from './document-symbol.ts'
import {
    inputArray,
    inputDate,
    inputObject,
    inputText,
    invoiceParty,
    optionalDate,
    optionalText,
} from './input.ts'
import { expected, inputRule, invoiceErrors } from './issues.ts'
import { readLines } from './lines.ts'
import { readOrder, readPrecedingInvoices } from './order-input.ts'
import { invoicePayment } from './payment.ts'
import { registerInvoice } from './profile-cache.ts'
import { defaultTax, taxBreakdown } from './tax.ts'
import type { InvoiceXmlCheck } from './Types/generated-xml.types.ts'
import type { InvoiceErrorOptions } from './Types/invoice-error.types.ts'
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

/** The amounts of the lines, allowances and charges with their VAT and the totals. */
function readAmounts(input: InvoiceInput, report: ReportMistake) {
    const invoiceTax = defaultTax(input.tax, report)
    const groups: TaxGroups = new Map()
    const context = { invoiceTax, groups, report }
    const lines = readLines(input.lines, context)
    const charges = readAllowances(
        input.charges,
        'charges',
        lines.complete,
        context,
    )
    const allowances = readAllowances(
        input.allowances,
        'allowances',
        lines.complete && charges.complete,
        context,
    )
    const prepaid =
        input.prepaidAmount === undefined
            ? undefined
            : readCents(input.prepaidAmount, 'prepaidAmount', report)
    const { taxTotal, subtotals } = taxBreakdown(groups)
    const taxExclusive = lines.cents + charges.cents - allowances.cents
    const taxInclusive = taxExclusive + taxTotal
    const prepaidAmount = decimalAmount(prepaid ?? 0n)
    return {
        tax: invoiceTax.read?.tax,
        lines: lines.items,
        charges: charges.items,
        allowances: allowances.items,
        prepaidAmount: prepaid === undefined ? undefined : prepaidAmount,
        taxBreakdown: subtotals,
        totals: Object.freeze({
            lineNetAmount: decimalAmount(lines.cents),
            allowanceTotal: decimalAmount(allowances.cents),
            chargeTotal: decimalAmount(charges.cents),
            taxExclusive: decimalAmount(taxExclusive),
            taxTotal: decimalAmount(taxTotal),
            taxInclusive: decimalAmount(taxInclusive),
            prepaidAmount,
            payableAmount: decimalAmount(taxInclusive - (prepaid ?? 0n)),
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
    if (typeof type !== 'string' || !Object.hasOwn(invoiceTypeCodes, type)) {
        report(
            'type',
            expected('"invoice", "credit-note" or "corrected-invoice"', type),
        )
    }
    const precedingInvoices = readPrecedingInvoices(
        input.precedingInvoices,
        type,
        report,
    )
    const seller = invoiceParty(input.seller, 'seller', report)
    const buyer = invoiceParty(input.buyer, 'buyer', report)
    const payment = invoicePayment(input.payment, report)
    const amounts = readAmounts(input, report)
    const buyerReference = optionalText(
        input.buyerReference,
        'buyerReference',
        report,
    )
    const order = readOrder(input, report)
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
        precedingInvoices,
        seller,
        buyer,
        buyerReference,
        ...order,
        payment,
        paymentTerms,
        notes,
        ...amounts,
    }
}

/** Gives the mistakes to `onError`, or throws them. */
export function reportIssues(
    issues: readonly InvoiceIssue[],
    { onError }: Partial<InvoiceErrorOptions> = {},
): undefined {
    const error = invoiceErrors(issues)
    if (onError === undefined) throw error
    onError(error)
}

/** `createInvoice()` with the mistakes that were found before. */
export function newInvoice(
    source: InvoiceInput,
    options?: Partial<InvoiceErrorOptions>,
    found: readonly InvoiceIssue[] = [],
): Invoice | undefined {
    const issues = [...found]
    const invoice = readInvoice(source, (path, message, rule = inputRule) => {
        issues.push({ rule, path, message })
    })
    if (invoice === undefined || issues.length > 0)
        return reportIssues(issues, options)
    Object.defineProperty(invoice, invoiceDocument, { enumerable: false })
    Object.freeze(invoice)
    registerInvoice(invoice)
    return invoice
}

/**
 * @experimental Creates an immutable invoice. Line and VAT amounts are
 * rounded to two decimal places once and shared by every output.
 *
 * Wrong values and unknown fields throw one `INVOICE_INVALID` error that
 * names each of them with its path, and `error.issues` lists them. With
 * `onError`, a form gets this error without a `try`:
 *
 * ```ts
 * const invoice = createInvoice(draft, {
 *     onError: (error) => showIssues(error.issues),
 * })
 * if (!invoice) return
 * ```
 */
export function createInvoice(
    source: InvoiceInput,
    options?: { readonly onError?: undefined },
): Invoice
export function createInvoice(
    source: InvoiceInput,
    options: Partial<InvoiceErrorOptions>,
): Invoice | undefined
// For `inputs.map(createInvoice)`, `ReturnType` and `Parameters`.
export function createInvoice(source: InvoiceInput): Invoice
export function createInvoice(
    source: InvoiceInput,
    options?: Partial<InvoiceErrorOptions>,
): Invoice | undefined {
    return newInvoice(source, options)
}
