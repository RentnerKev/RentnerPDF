// What createInvoice() and the outputs say about a wrong invoice.
import {
    createInvoice,
    type InvoiceInput,
    RentnerPdfError,
} from '../../index.ts'

/** The `INVOICE_INVALID` error of `run` with its issues. */
export function mistakesOf(run: () => unknown) {
    try {
        run()
    } catch (error) {
        if (!(error instanceof RentnerPdfError)) throw error
        const { code, message, path, details, issues = [] } = error
        return { code, message, path, details, issues }
    }
    throw new Error('Expected the invoice to be wrong')
}

/** The error of `createInvoice()` for a wrong input of any type. */
export function invoiceMistakes(input: object) {
    return mistakesOf(() => createInvoice(input as InvoiceInput))
}
