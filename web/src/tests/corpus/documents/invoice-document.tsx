// The pages of `<InvoiceDocument>`, without the XML and the PDF/A standard: a
// short invoice with a logo and own texts, one over two pages on stationery
// with own classes, and a credit note in English with all references.
import {
    createInvoice,
    Document,
    InvoiceDocument,
    type InvoiceDocumentProps,
    type InvoiceInput,
} from '../../../index.ts'
import type { PdfElement, PdfNode } from '../../../jsx/Types/element.types.ts'
import { corpusImage } from '../images.ts'

const order: InvoiceInput = {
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
        contact: {
            name: 'Buchhaltung',
            telephone: '+49 30 12345678',
            email: 'rechnungen@muster-it.example.com',
        },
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
            description: 'Mit Übergabe und Dokumentation',
            quantity: 3,
            unit: 'hour',
            unitPrice: 85,
            allowances: [{ percentage: 10, reason: 'Stammkundenrabatt' }],
        },
    ],
    payment: { iban: 'DE02120300000000202051' },
    paymentTerms: 'Zahlbar ohne Abzug.',
}

const devices: InvoiceInput = {
    ...order,
    number: 'RE-2026-0043',
    lines: Array.from({ length: 24 }, (_, index) => ({
        name: `Netzwerkkabel ${index + 1} m`,
        sellerItemId: `NK-${100 + index}`,
        quantity: 24 - index,
        unit: 'piece',
        unitPrice: 4.95 + index,
    })),
    charges: [{ amount: 6.9, reason: 'Versand' }],
    prepaidAmount: 500,
}

const returned: InvoiceInput = {
    ...order,
    type: 'credit-note',
    number: 'GS-2026-0007',
    tax: 'intra-community-supply',
    buyer: {
        ...order.buyer,
        name: 'Exemple SARL',
        address: {
            line1: 'Rue de l’Exemple 2',
            postalCode: '75001',
            city: 'Paris',
            countryCode: 'FR',
        },
        vatId: 'FR12345678901',
    },
    delivery: {
        partyName: 'Entrepôt Exemple',
        address: {
            line1: 'Quai 3',
            postalCode: '69001',
            city: 'Lyon',
            countryCode: 'FR',
        },
    },
    precedingInvoices: [{ number: 'RE-2026-0041', issueDate: '2026-11-02' }],
    purchaseOrderReference: 'PO-2026-118',
    contractReference: 'CONTRACT-2026-3',
    projectReference: 'PROJ-2026-7',
    invoicingPeriod: { start: '2026-11-01', end: '2026-11-30' },
    lines: [{ name: 'Solar module', quantity: 2, unitPrice: 117 }],
    dueDate: undefined,
    payment: undefined,
    paymentTerms: 'We transfer the amount to your account.',
}

/** The pages of an invoice, which the corpus holds without the attached XML. */
function pagesOf(props: InvoiceDocumentProps<PdfNode>): PdfNode {
    const { children } = InvoiceDocument(props).props as {
        readonly children: PdfNode
    }
    return children
}

export function InvoiceDocuments(): PdfElement {
    return (
        <Document title="Rechnungen" lang="de">
            {pagesOf({
                invoice: createInvoice(order),
                logo: corpusImage('images/seal.svg'),
                intro: 'Vielen Dank für Ihren Auftrag. Wir berechnen Ihnen:',
                outro: 'Mit freundlichen Grüßen\nMuster IT GmbH',
            })}
            {pagesOf({
                invoice: createInvoice(devices),
                letterhead: corpusImage('pdf/letterhead.pdf'),
                classNames: {
                    title: 'text-teal-700',
                    header: 'bg-teal-700 text-white',
                },
            })}
            {pagesOf({ invoice: createInvoice(returned) })}
        </Document>
    )
}
