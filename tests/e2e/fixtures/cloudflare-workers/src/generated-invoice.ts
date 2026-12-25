// invoiceToXml() in a Worker: the bundled invoice module validates the XML
// it writes synchronously, with the full EN 16931 rules. Placeholder data.
import {
    createInvoice,
    type InvoiceInput,
    invoiceToXml,
    RentnerPdfError,
} from '@rentnerkev/pdf'

function party(name: string, city: string, countryCode: string) {
    return {
        name,
        address: { city, postalCode: '10115', countryCode },
    }
}

const input = {
    number: 'RE-1003',
    issueDate: '2026-12-01',
    dueDate: '2026-12-15',
    currency: 'EUR',
    seller: {
        ...party('Example Seller', 'Berlin', 'DE'),
        vatId: 'DE123456789',
    },
    buyer: party('Example Buyer', 'Hamburg', 'DE'),
    lines: [
        {
            name: 'Consulting',
            unitCode: 'HUR',
            quantity: '1',
            unitPrice: '100.00',
            tax: { category: 'S', rate: '19' },
        },
    ],
} satisfies InvoiceInput

/** What invoiceToXml() makes of a valid invoice and of one in country ZZ. */
export function generatedInvoice(): Response {
    const valid = invoiceToXml(createInvoice(input), { format: 'factur-x' })
    const unknownCountry = createInvoice({
        ...input,
        buyer: party('Example Buyer', 'Hamburg', 'ZZ'),
    })
    let invalid = 'accepted'
    try {
        invoiceToXml(unknownCountry, { format: 'factur-x' })
    } catch (error) {
        if (!(error instanceof RentnerPdfError)) throw error
        invalid = `${error.code} ${error.details?.rule} ${error.details?.validation}`
    }
    return Response.json({ valid: valid.startsWith('<?xml'), invalid })
}
