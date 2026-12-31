// Credit notes and corrected invoices: documents about an invoice that the
// buyer already has.
import { newInvoice, reportIssues } from './create-invoice.ts'
import { languageOfCountry } from './invoice-language.ts'
import { expected, inputRule } from './issues.ts'
import { isSameTax } from './tax.ts'
import type { InvoiceErrorOptions } from './Types/invoice-error.types.ts'
import type {
    Invoice,
    InvoiceChanges,
    InvoiceInput,
    InvoiceIssue,
    InvoiceType,
} from './Types/invoice.types.ts'

type FollowUpType = Exclude<InvoiceType, 'invoice'>

/** Fits every way in which the buyer gets the amount, now or later. */
const creditTerms = {
    de: 'Dieser Betrag wird Ihnen gutgeschrieben.',
    en: 'This amount will be credited to you.',
}

/** `items` without the VAT that they have from the invoice. */
function withoutTax<Item extends Pick<InvoiceInput, 'tax'>>(
    items: readonly Item[] | undefined,
    invoiceTax: InvoiceInput['tax'],
): readonly Item[] | undefined {
    if (!Array.isArray(items)) return items
    return items.map((item: Item) =>
        isSameTax(item?.tax, invoiceTax) ? { ...item, tax: undefined } : item,
    )
}

/** Why there can be no credit note or corrected invoice of these values. */
function refusal(
    invoice: InvoiceInput,
    changes: InvoiceChanges,
): Omit<InvoiceIssue, 'rule'> | undefined {
    if (typeof invoice !== 'object' || invoice === null)
        return {
            path: 'invoice',
            message: expected('an invoice from createInvoice()', invoice),
        }
    if (invoice.type === 'credit-note')
        return {
            path: 'invoice',
            message:
                'Expected an invoice, but got a credit note. The buyer does not pay it, so it cannot be credited or replaced by a corrected invoice',
        }
    // Without any changes, the number and the date are what is missing.
    return typeof (changes ?? {}) === 'object'
        ? undefined
        : {
              path: 'changes',
              message: expected(
                  'an object with the number and issueDate of the new document',
                  changes,
              ),
          }
}

/** Another `type` in the changes, which TypeScript does not allow. */
function typeIssues(
    changes: InvoiceChanges,
    type: FollowUpType,
): InvoiceIssue[] {
    const given: unknown = Reflect.get(changes ?? {}, 'type')
    return given === undefined || given === type
        ? []
        : [
              {
                  rule: inputRule,
                  path: 'type',
                  message: expected(`"${type}", the default`, given),
              },
          ]
}

/**
 * A document of `type` about `invoice`: `changes`, or else the values of the
 * invoice that `defaults` does not replace.
 */
function followUp(
    type: FollowUpType,
    invoice: InvoiceInput,
    changes: InvoiceChanges,
    defaults: Partial<InvoiceInput>,
    options: Partial<InvoiceErrorOptions> | undefined,
): Invoice | undefined {
    const issue = refusal(invoice, changes)
    if (issue !== undefined)
        return reportIssues([{ rule: inputRule, ...issue }], options)
    const { number, issueDate, tax } = invoice
    // The lines of a finished invoice have its VAT, and a new one is for them.
    const items =
        changes?.tax === undefined
            ? {}
            : {
                  lines: withoutTax(invoice.lines, tax),
                  charges: withoutTax(invoice.charges, tax),
                  allowances: withoutTax(invoice.allowances, tax),
              }
    const input = {
        ...invoice,
        ...items,
        precedingInvoices: [{ number, issueDate }],
        ...defaults,
        ...changes,
        // Never those of the invoice, also if somebody forgets the new ones.
        number: changes?.number,
        issueDate: changes?.issueDate,
        type,
    }
    // It reports a field that is `undefined` but must not be.
    return newInvoice(input as InvoiceInput, options, typeIssues(changes, type))
}

/**
 * @experimental Credits an invoice, all of it or only the `lines` that the
 * changes name:
 *
 * ```ts
 * const credit = createCreditNote(invoice, {
 *     number: 'GS-2026-0007',
 *     issueDate: '2026-12-30',
 * })
 * ```
 *
 * It names the invoice in `precedingInvoices` and has its parties, references
 * and delivery. It has nothing that asks the buyer to pay: no `payment`, due
 * date, prepaid amount or notes. The `paymentTerms` say that the buyer gets the
 * amount, in German for a buyer in Germany, Austria or Liechtenstein and in
 * English for all others. With `lines`, the charges and allowances of the whole
 * invoice stay out as well. Every field can be set in the changes.
 *
 * Mistakes are reported as by `createInvoice()`, also to `onError`.
 */
export function createCreditNote(
    invoice: InvoiceInput,
    changes: InvoiceChanges,
    options?: { readonly onError?: undefined },
): Invoice
export function createCreditNote(
    invoice: InvoiceInput,
    changes: InvoiceChanges,
    options: Partial<InvoiceErrorOptions>,
): Invoice | undefined
// For `ReturnType` and `Parameters`.
export function createCreditNote(
    invoice: InvoiceInput,
    changes: InvoiceChanges,
): Invoice
export function createCreditNote(
    invoice: InvoiceInput,
    changes: InvoiceChanges,
    options?: Partial<InvoiceErrorOptions>,
): Invoice | undefined {
    const buyer = changes?.buyer ?? invoice?.buyer
    const defaults = {
        ...(changes?.lines && { charges: undefined, allowances: undefined }),
        dueDate: undefined,
        payment: undefined,
        prepaidAmount: undefined,
        notes: undefined,
        paymentTerms:
            creditTerms[languageOfCountry(buyer?.address?.countryCode)],
    }
    return followUp('credit-note', invoice, changes, defaults, options)
}

/**
 * @experimental Replaces an invoice that the buyer already has: the whole
 * invoice again, with its right values.
 *
 * ```ts
 * const corrected = createCorrection(invoice, {
 *     number: 'RE-2026-0051',
 *     issueDate: '2026-12-30',
 *     lines,
 * })
 * ```
 *
 * It names the invoice in `precedingInvoices` and has everything else of it,
 * also the payment and the prepaid amount, unless the changes set it. A payment
 * reference that is the number of the invoice becomes the new number. A new
 * `tax` is that of all lines, charges and allowances that had the VAT of the
 * invoice.
 *
 * Mistakes are reported as by `createInvoice()`, also to `onError`.
 */
export function createCorrection(
    invoice: InvoiceInput,
    changes: InvoiceChanges,
    options?: { readonly onError?: undefined },
): Invoice
export function createCorrection(
    invoice: InvoiceInput,
    changes: InvoiceChanges,
    options: Partial<InvoiceErrorOptions>,
): Invoice | undefined
// For `ReturnType` and `Parameters`.
export function createCorrection(
    invoice: InvoiceInput,
    changes: InvoiceChanges,
): Invoice
export function createCorrection(
    invoice: InvoiceInput,
    changes: InvoiceChanges,
    options?: Partial<InvoiceErrorOptions>,
): Invoice | undefined {
    const payment = invoice?.payment
    // Buyers transfer the new invoice with its own number.
    const defaults =
        payment?.reference !== undefined && payment.reference === invoice.number
            ? { payment: { ...payment, reference: changes?.number } }
            : {}
    return followUp('corrected-invoice', invoice, changes, defaults, options)
}
