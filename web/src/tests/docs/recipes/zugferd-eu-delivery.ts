// Snippet of docs/recipes/zugferd.md: goods for a company in another EU country.
// #region eu-delivery
import { createInvoice, type InvoiceInput } from '@rentnerkev/pdf'

const buyer = {
    name: 'Beispiel Handels GmbH',
    address: {
        line1: 'Beispielgasse 5',
        postalCode: '1010',
        city: 'Wien',
        countryCode: 'AT',
    },
    vatId: 'ATU12345678',
}

export function euDelivery(order: Omit<InvoiceInput, 'buyer' | 'tax'>) {
    return createInvoice({
        ...order,
        buyer,
        // The VAT identifier of the seller is part of the order.
        deliveryDate: '2026-11-30',
        delivery: { address: buyer.address },
        tax: { category: 'K', rate: 0 },
    })
}
// #endregion eu-delivery
