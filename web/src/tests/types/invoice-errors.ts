// Type-level tests of the functions that make an invoice: `undefined` only
// comes with `onError`, and the error lists its mistakes.
import { expectTypeOf } from 'bun:test'
import {
    createCorrection,
    createCreditNote,
    createInvoice,
    type Invoice,
    type InvoiceChanges,
    type InvoiceErrorOptions,
    type InvoiceInput,
    type InvoiceIssue,
    RentnerPdfError,
} from '../../index.ts'

declare const draft: InvoiceInput
declare const invoice: Invoice
declare const changes: InvoiceChanges
declare const options: Partial<InvoiceErrorOptions>
function onError() {}

expectTypeOf(createInvoice(draft)).toEqualTypeOf<Invoice>()
expectTypeOf(createInvoice(draft, {})).toEqualTypeOf<Invoice>()
expectTypeOf<ReturnType<typeof createInvoice>>().toEqualTypeOf<Invoice>()
expectTypeOf([draft].map(createInvoice)).toEqualTypeOf<Invoice[]>()
for (const reported of [
    createInvoice(draft, { onError }),
    createInvoice(draft, options),
    createCreditNote(invoice, changes, { onError }),
    createCreditNote(invoice, changes, options),
    createCorrection(invoice, changes, { onError }),
    createCorrection(invoice, changes, options),
]) {
    // @ts-expect-error -- with onError, there may be no invoice
    void reported.number
    expectTypeOf(reported).toEqualTypeOf<Invoice | undefined>()
}
expectTypeOf(createCreditNote(invoice, changes)).toEqualTypeOf<Invoice>()
expectTypeOf(createCorrection(draft, changes, {})).toEqualTypeOf<Invoice>()

createInvoice(draft, {
    onError: (error) => {
        expectTypeOf(error).toExtend<RentnerPdfError>()
        expectTypeOf(error.code).toEqualTypeOf<'INVOICE_INVALID'>()
        expectTypeOf(error.issues).toEqualTypeOf<readonly InvoiceIssue[]>()
    },
})
expectTypeOf<RentnerPdfError['issues']>().toEqualTypeOf<
    readonly InvoiceIssue[] | undefined
>()

const dated = { number: 'CN-1', issueDate: '2026-12-30' }
// Every other field of `createInvoice()`, also to leave one out.
createCreditNote(invoice, { ...dated, notes: ['Returned'], tax: 7 })
createCorrection(invoice, { ...dated, dueDate: undefined })
// @ts-expect-error -- a new document has a number of its own
createCreditNote(invoice, { issueDate: '2026-12-30' })
// @ts-expect-error -- and a date
createCorrection(invoice, { number: 'INV-2' })
// @ts-expect-error -- the function decides on the type
createCreditNote(invoice, { ...dated, type: 'invoice' })
// @ts-expect-error -- as in createInvoice()
createCorrection(invoice, { ...dated, discount: 5 })
