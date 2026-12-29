// Snippet of docs/recipes/zugferd.md: a credit note and a corrected invoice
// from a finished invoice.
// #region correction
import { createInvoice, type Invoice, type InvoiceInput } from '@rentnerkev/pdf'

/** Cancels an invoice: the buyer gets all of its lines back. */
export function creditNoteOf(
    invoice: Invoice,
    number: string,
    issueDate: string,
) {
    return createInvoice({
        ...invoice,
        type: 'credit-note',
        number,
        issueDate,
        precedingInvoices: [
            { number: invoice.number, issueDate: invoice.issueDate },
        ],
        // The payment goes the other way.
        prepaidAmount: undefined,
        payment: undefined,
        dueDate: undefined,
        paymentTerms: 'Wir überweisen den Betrag auf Ihr Konto.',
    })
}

/** The whole invoice again, with other values such as its lines. */
export function correctionOf(
    invoice: Invoice,
    changes: Partial<InvoiceInput> & Pick<InvoiceInput, 'number' | 'issueDate'>,
) {
    return createInvoice({
        ...invoice,
        ...changes,
        type: 'corrected-invoice',
        precedingInvoices: [
            { number: invoice.number, issueDate: invoice.issueDate },
        ],
    })
}
// #endregion correction
