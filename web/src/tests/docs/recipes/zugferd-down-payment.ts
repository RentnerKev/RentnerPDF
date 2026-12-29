// Snippet of docs/recipes/zugferd.md: an invoice with a discount, shipping and
// a down payment.
// #region down-payment
import { createInvoice, type InvoiceInput } from '@rentnerkev/pdf'

/** The invoice for an order whose down payment has arrived. */
export function finalInvoice(order: Omit<InvoiceInput, 'lines'>) {
    return createInvoice({
        ...order,
        lines: [
            {
                name: 'Einrichtung Firewall',
                quantity: 3,
                unitCode: 'HUR',
                unitPrice: 85,
                allowances: [{ percentage: 10, reason: 'Treuerabatt' }],
            },
        ],
        charges: [{ amount: 6.9, reason: 'Versand' }],
        prepaidAmount: 50,
    })
}
// #endregion down-payment
