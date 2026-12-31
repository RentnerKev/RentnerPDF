// The ZUGFeRD recipe and Standards workflow render this sample on stationery.

// #region invoice
import { writeFile } from 'node:fs/promises'
import {
    createEngine,
    createInvoice,
    file,
    InvoiceDocument,
} from '@rentnerkev/pdf'

const invoice = createInvoice({
    number: 'RE-2026-0042',
    issueDate: '2026-12-01',
    dueDate: '2026-12-15',
    deliveryDate: '2026-11-30',
    currency: 'EUR',
    seller: {
        name: 'Muster IT GmbH',
        address: {
            line1: 'Musterstraße 1',
            postalCode: '12345',
            city: 'Musterstadt',
            countryCode: 'DE',
        },
        vatId: 'DE123456789',
    },
    buyer: {
        name: 'Beispiel AG',
        address: {
            line1: 'Beispielweg 2',
            postalCode: '54321',
            city: 'Beispielstadt',
            countryCode: 'DE',
        },
    },
    buyerReference: 'PO-2026-118',
    tax: 19,
    lines: [
        {
            name: 'IT-Wartungsvertrag Dezember 2026',
            quantity: 1,
            unitPrice: 450,
        },
        {
            name: 'Einrichtung Firewall',
            quantity: 3,
            unit: 'hour',
            unitPrice: 85,
        },
    ],
    payment: { iban: 'DE02120300000000202051' },
    paymentTerms: 'Zahlbar ohne Abzug.',
})

const document = (
    <InvoiceDocument
        invoice={invoice}
        letterhead={file('letterhead.pdf')}
        intro="Vielen Dank für Ihren Auftrag. Wir berechnen Ihnen:"
    />
)

using engine = await createEngine()
const result = await engine.renderDetailed(document)
await writeFile('RE-2026-0042.pdf', result.pdf)
// #endregion invoice

export { result }
