// Snippet of docs/recipes/zugferd.md: credit notes and a corrected invoice
// from a finished invoice. Placeholder data only.
import { createInvoice } from '@rentnerkev/pdf'

const party = {
    name: 'Muster IT GmbH',
    address: { city: 'Musterstadt', postalCode: '12345', countryCode: 'DE' },
    vatId: 'DE123456789',
}

const invoice = createInvoice({
    number: 'RE-2026-0042',
    issueDate: '2026-12-01',
    dueDate: '2026-12-15',
    currency: 'EUR',
    seller: party,
    buyer: party,
    tax: 19,
    lines: [
        {
            name: 'Einrichtung Firewall',
            quantity: 3,
            unit: 'hour',
            unitPrice: 85,
        },
    ],
    prepaidAmount: 50,
})

// #region correction
import { createCorrection, createCreditNote } from '@rentnerkev/pdf'

// Cancels the invoice: the buyer gets all of it back.
const credit = createCreditNote(invoice, {
    number: 'GS-2026-0007',
    issueDate: '2026-12-10',
})

// Gives back one of the three hours.
const partialCredit = createCreditNote(invoice, {
    number: 'GS-2026-0008',
    issueDate: '2026-12-10',
    lines: [
        {
            name: 'Einrichtung Firewall',
            quantity: 1,
            unit: 'hour',
            unitPrice: 85,
        },
    ],
})

// Replaces the invoice: all of it again, with two hours.
const corrected = createCorrection(invoice, {
    number: 'RE-2026-0051',
    issueDate: '2026-12-10',
    lines: [
        {
            name: 'Einrichtung Firewall',
            quantity: 2,
            unit: 'hour',
            unitPrice: 85,
        },
    ],
})
// #endregion correction

export { corrected, credit, invoice, partialCredit }
