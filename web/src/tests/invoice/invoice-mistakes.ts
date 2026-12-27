// What createInvoice() and the outputs say about a wrong invoice.
import {
    createInvoice,
    type InvoiceInput,
    type InvoiceIssue,
    RentnerPdfError,
} from '../../index.ts'

/** The `INVOICE_INVALID` error of `run` with the issues of its details. */
export function mistakesOf(run: () => unknown) {
    try {
        run()
    } catch (error) {
        if (!(error instanceof RentnerPdfError)) throw error
        const { code, message, path, details } = error
        const issues = JSON.parse(details?.issues ?? '[]') as InvoiceIssue[]
        return { code, message, path, details, issues }
    }
    throw new Error('Expected the invoice to be wrong')
}

/** The error of `createInvoice()` for a wrong input of any type. */
export function invoiceMistakes(input: object) {
    return mistakesOf(() => createInvoice(input as InvoiceInput))
}
