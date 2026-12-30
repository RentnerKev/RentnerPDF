// Type-level tests of `openInvoice()`: what is known about the result, and
// that the data has the names of `createInvoice()`.
import { expectTypeOf } from 'bun:test'
import {
    openInvoice,
    type Invoice,
    type InvoiceProblemCode,
    type InvoiceSource,
    type ReceivedInvoice,
} from '../../index.ts'
import { openInvoice as openOnPage } from '../../browser.ts'
import { openInvoice as openInWorker } from '../../workerd.ts'

declare const file: File

export async function read() {
    const received = await openInvoice(file)
    // @ts-expect-error -- there may be no invoice
    void received.invoice.number
    // @ts-expect-error -- nor something to validate
    void received.validate()
    if (!received.invoice) {
        expectTypeOf(received.message).toEqualTypeOf<string>()
        expectTypeOf(received.code).toEqualTypeOf<InvoiceProblemCode>()
        return undefined
    }
    expectTypeOf(received.invoice).toEqualTypeOf<ReceivedInvoice>()
    expectTypeOf(received.message).toEqualTypeOf<undefined>()
    const { valid, errors, message } = await received.validate()
    expectTypeOf(valid).toEqualTypeOf<boolean>()
    expectTypeOf(errors[0]?.rule).toEqualTypeOf<string | undefined>()
    expectTypeOf(message).toEqualTypeOf<string | undefined>()
    // @ts-expect-error -- the name comes from the invoice
    await received.toPdf({ fileName: 'invoice.xml' })
    return received.invoice.seller.address.city
}

export async function destructured() {
    const { invoice, message } = await openInvoice(file)
    if (!invoice) return message.toUpperCase()
    return invoice.totals.payableAmount
}

expectTypeOf<
    Blob | ArrayBuffer | Uint8Array | string
>().toExtend<InvoiceSource>()
expectTypeOf(openOnPage).toEqualTypeOf<typeof openInvoice>()
expectTypeOf(openInWorker).toEqualTypeOf<typeof openInvoice>()

// The fields that only a written invoice has: the VAT of all lines, which is
// in each line, and the paid amount, which is in the totals.
type OnlyWritten = 'tax' | 'prepaidAmount'
type Names<Part> = Extract<keyof Part, string>
type Item<List> = List extends readonly (infer Entry)[] ? Entry : never
expectTypeOf<Exclude<Names<Invoice>, OnlyWritten>>().toExtend<
    keyof ReceivedInvoice
>()
expectTypeOf<Names<Invoice['seller']>>().toExtend<
    keyof ReceivedInvoice['seller']
>()
expectTypeOf<Names<Invoice['seller']['address']>>().toExtend<
    keyof ReceivedInvoice['seller']['address']
>()
expectTypeOf<Names<Invoice['totals']>>().toExtend<
    keyof ReceivedInvoice['totals']
>()
expectTypeOf<Names<Item<Invoice['lines']>>>().toExtend<
    keyof Item<ReceivedInvoice['lines']>
>()
