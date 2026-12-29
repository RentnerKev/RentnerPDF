// Snippet of docs/recipes/zugferd.md: an invoice that the seller collects.
// #region direct-debit
import { createInvoice, type InvoiceInput } from '@rentnerkev/pdf'

/** The invoice of a customer who has given a SEPA mandate. */
export function collectedInvoice(order: Omit<InvoiceInput, 'payment'>) {
    return createInvoice({
        ...order,
        // The day on which the amount is collected.
        dueDate: '2026-12-15',
        paymentTerms: undefined,
        payment: {
            meansCode: '59',
            mandateReference: 'M-1042',
            creditorId: 'DE98 ZZZ 09999999999',
            debitedIban: 'DE02 1203 0000 0000 2020 51',
        },
    })
}
// #endregion direct-debit
