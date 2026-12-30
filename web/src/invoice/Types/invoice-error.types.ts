import type { RentnerPdfError } from '../../engine/errors.ts'
import type { InvoiceIssue } from './invoice.types.ts'

/** @experimental The error that names every mistake in an invoice. */
export type InvoiceError = RentnerPdfError & {
    readonly code: 'INVOICE_INVALID'
    readonly issues: readonly InvoiceIssue[]
}

/** @experimental A function for the mistakes, so that no `try` is needed. */
export interface InvoiceErrorOptions {
    /**
     * Gets the error with all mistakes: `error.issues` has the `path`, the
     * `message` and the `rule` of each. There is no invoice then, but
     * `undefined`.
     */
    readonly onError: (error: InvoiceError) => void
}
