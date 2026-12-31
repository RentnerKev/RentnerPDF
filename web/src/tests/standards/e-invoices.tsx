import {
    createCreditNote,
    createInvoice,
    Document,
    InvoiceDate,
    InvoiceDocument,
    type InvoiceInput,
    InvoiceLines,
    InvoiceNotes,
    InvoiceParty,
    InvoicePaymentTerms,
    InvoiceReferences,
    InvoiceTitle,
    type InvoiceTax,
    InvoiceTotals,
    type InvoiceType,
    Page,
} from '@rentnerkev/pdf'

const header = {
    issueDate: '2026-12-01',
    deliveryDate: '2026-11-30',
    dueDate: '2026-12-15',
    currency: 'EUR',
    buyerReference: 'BUYER-2026-42',
    seller: {
        name: 'Example Seller',
        address: {
            line1: 'Example Street 1',
            city: 'Berlin',
            postalCode: '10115',
            countryCode: 'DE',
        },
        vatId: 'DE123456789',
        electronicAddress: { id: 'seller@example.com', scheme: 'EM' },
        contact: {
            name: 'Accounts Receivable',
            telephone: '+49 30 12345678',
            email: 'accounts@example.com',
        },
    },
    buyer: {
        name: 'Example Buyer',
        address: {
            line1: 'Example Street 2',
            city: 'Hamburg',
            postalCode: '20095',
            countryCode: 'DE',
        },
        vatId: 'DE987654321',
        electronicAddress: { id: 'buyer@example.com', scheme: 'EM' },
    },
    payment: { iban: 'DE02120300000000202051' },
    paymentTerms: 'Pay by the due date.',
} satisfies Omit<InvoiceInput, 'number' | 'lines'>

const standardVat = { category: 'S', rate: '19' } satisfies InvoiceTax
const reducedVat = { category: 'S', rate: '7' } satisfies InvoiceTax
const service = {
    name: 'Consulting',
    unitCode: 'HUR',
    quantity: '1.25',
    unitPrice: '82.50',
    tax: standardVat,
}

const solarModule = {
    name: 'Solar module',
    unitCode: 'C62',
    quantity: 2,
    unitPrice: 117,
}
const austrianBuyer = {
    ...header.buyer,
    address: {
        ...header.buyer.address,
        city: 'Vienna',
        postalCode: '1010',
        countryCode: 'AT',
    },
    vatId: 'ATU12345678',
}

const order = {
    purchaseOrderReference: 'PO-2026-118',
    salesOrderReference: 'SO-2026-55',
    contractReference: 'CONTRACT-2026-3',
    projectReference: 'PROJ-2026-7',
    despatchAdviceReference: 'DN-2026-204',
    invoicingPeriod: { start: '2026-11-01', end: '2026-11-30' },
    delivery: {
        partyName: 'Example Warehouse',
        address: {
            line1: 'Example Dock 3',
            line2: 'Gate B',
            city: 'Bremen',
            postalCode: '28195',
            countryCode: 'DE',
        },
    },
} satisfies Partial<InvoiceInput>

const cases: Readonly<Record<string, InvoiceInput>> = {
    'multiple-vat-rates': {
        ...header,
        number: 'INV-2026-01',
        lines: [
            service,
            {
                name: 'Printed guide',
                unitCode: 'C62',
                quantity: '2',
                unitPrice: '9.95',
                tax: reducedVat,
            },
            {
                name: 'Solar module',
                unitCode: 'C62',
                quantity: '1',
                unitPrice: '117.00',
                tax: { category: 'Z', rate: '0' },
            },
        ],
    },
    'reverse-charge': {
        ...header,
        number: 'INV-2026-02',
        buyer: austrianBuyer,
        lines: [
            {
                ...service,
                tax: {
                    category: 'AE',
                    rate: '0',
                    exemptionReason: 'Reverse charge',
                    exemptionReasonCode: 'VATEX-EU-AE',
                },
            },
        ],
    },
    'small-business-exemption': {
        ...header,
        number: 'INV-2026-03',
        seller: {
            id: 'SELLER-2026',
            name: header.seller.name,
            address: header.seller.address,
            electronicAddress: header.seller.electronicAddress,
            contact: header.seller.contact,
            taxRegistrationId: '11234567890',
        },
        lines: [
            {
                ...service,
                tax: {
                    category: 'E',
                    rate: '0',
                    exemptionReason: 'Steuerbefreiung gemäß § 19 UStG',
                },
            },
        ],
    },
    'credit-note': {
        ...header,
        number: 'CN-2026-04',
        type: 'credit-note',
        deliveryDate: undefined,
        lines: [service],
    },
    'document-allowance': {
        ...header,
        number: 'INV-2026-05',
        lines: [service],
        allowances: [
            { amount: '5.00', tax: standardVat, reason: 'Volume discount' },
        ],
    },
    'allowances-and-charges': {
        ...header,
        number: 'INV-2026-06',
        lines: [
            {
                ...service,
                charges: [{ percentage: 25, reason: 'Weekend work' }],
                // 10.3125 of 103.13, rounded, and an allowance without a reason.
                allowances: [
                    { percentage: '12.5', reason: 'Loyalty discount' },
                    { amount: 3 },
                ],
            },
            {
                name: 'Printed guide',
                unitCode: 'C62',
                quantity: 3,
                unitPrice: 9.95,
                tax: reducedVat,
                allowances: [{ percentage: 100, reason: 'Free of charge' }],
            },
        ],
        charges: [
            { amount: 6.9, tax: standardVat, reason: 'Shipping' },
            { amount: 2.5, tax: reducedVat, reasonCode: 'FC' },
        ],
        allowances: [{ amount: 5, tax: standardVat }],
    },
    'down-payment': {
        ...header,
        number: 'INV-2026-07',
        lines: [service],
        charges: [{ amount: 6.9, tax: standardVat, reason: 'Shipping' }],
        prepaidAmount: 50,
    },
    'down-payment-above-total': {
        ...header,
        number: 'INV-2026-08',
        dueDate: undefined,
        paymentTerms: undefined,
        lines: [service],
        prepaidAmount: 150,
    },
    'order-details': {
        ...header,
        ...order,
        number: 'INV-2026-09',
        lines: [
            {
                ...service,
                description: 'Review of the network & its documentation',
                period: { start: '2026-11-16', end: '2026-11-20' },
                allowances: [{ percentage: 10, reason: 'Loyalty discount' }],
            },
            {
                name: 'Printed guide',
                sellerItemId: 'ART-1001',
                buyerItemId: 'B-77',
                standardId: { id: '04012345123456', scheme: '0160' },
                period: { start: '2026-11-23' },
                unitCode: 'C62',
                quantity: 2,
                unitPrice: 9.95,
                tax: reducedVat,
            },
        ],
    },
    'order-details-credit-note': {
        ...header,
        ...order,
        number: 'CN-2026-10',
        type: 'credit-note',
        // UBL has no place for the number of the sales order alone.
        purchaseOrderReference: undefined,
        invoicingPeriod: { end: '2026-11-30' },
        delivery: { address: order.delivery.address },
        lines: [{ ...service, sellerItemId: 'SRV-1' }],
    },
    'corrected-invoice': {
        ...header,
        number: 'INV-2026-11',
        type: 'corrected-invoice',
        precedingInvoices: [{ number: 'INV-2026-01', issueDate: '2026-11-30' }],
        lines: [{ ...service, quantity: 1 }],
    },
    'credit-note-of-an-invoice': {
        ...header,
        number: 'CN-2026-12',
        type: 'credit-note',
        // The date is only necessary if the number is not unique.
        precedingInvoices: [{ number: 'INV-2026-01' }],
        lines: [service],
    },
    'intra-community-supply': {
        ...header,
        number: 'INV-2026-14',
        buyer: austrianBuyer,
        delivery: { address: austrianBuyer.address },
        lines: [solarModule],
        charges: [{ amount: 25, reason: 'Shipping' }],
        tax: { category: 'K', rate: 0 },
    },
    export: {
        ...header,
        number: 'INV-2026-15',
        buyer: {
            ...header.buyer,
            address: {
                ...header.buyer.address,
                city: 'Zurich',
                postalCode: '8001',
                countryCode: 'CH',
            },
            vatId: undefined,
        },
        lines: [solarModule],
        allowances: [{ amount: 7 }],
        tax: {
            category: 'G',
            rate: 0,
            exemptionReason: 'Export of goods to Switzerland',
        },
    },
    'outside-the-scope-of-vat': {
        ...header,
        number: 'INV-2026-16',
        seller: {
            ...header.seller,
            vatId: undefined,
            taxRegistrationId: '11234567890',
            legalRegistrationId: 'HRB 1234',
        },
        buyer: { ...header.buyer, vatId: undefined },
        lines: [
            {
                name: 'Compensation for a damaged device',
                unitCode: 'C62',
                quantity: 1,
                unitPrice: 240,
            },
        ],
        charges: [{ amount: 10, reason: 'Handling' }],
        allowances: [{ amount: 5 }],
        tax: { category: 'O', rate: 0 },
    },
    'direct-debit': {
        ...header,
        number: 'INV-2026-13',
        paymentTerms: undefined,
        payment: {
            meansCode: '59',
            mandateReference: 'M-2026-1042',
            creditorId: 'DE98 ZZZ 09999999999',
            debitedIban: 'DE02 1203 0000 0000 2020 51',
            reference: 'INV-2026-13',
        },
        lines: [service],
    },
    // It has no payment, but XRechnung asks for payment instructions.
    'cancelled-invoice': createCreditNote(
        {
            ...header,
            number: 'INV-2026-17',
            lines: [service],
            charges: [
                { amount: 10, tax: standardVat, reason: 'Express delivery' },
            ],
            prepaidAmount: 20,
        },
        { number: 'CN-2026-17', issueDate: '2026-12-10' },
    ),
}

const titles: Readonly<Record<InvoiceType, string>> = {
    invoice: 'Invoice',
    'credit-note': 'Credit note',
    'corrected-invoice': 'Corrected invoice',
}

/**
 * The sample invoices with two documents in `lang`: one of the single
 * components, and `complete` of `<InvoiceDocument>`. The workflow validates
 * them in English.
 */
export function eInvoiceSamples(lang = 'en') {
    return Object.entries(cases).map(([name, input]) => {
        const invoice = createInvoice(input)
        const title = `${titles[invoice.type]} ${invoice.number}`
        const document = (
            <Document
                title={title}
                lang={lang}
                creationDate="2026-12-01T09:30:00+01:00"
                eInvoice={{ invoice, profile: 'EN 16931' }}
            >
                <Page size="A4" className="p-[20mm] text-[10pt]">
                    <InvoiceTitle className="mb-4 text-lg font-bold" />
                    <InvoiceDate />
                    <InvoiceParty party="seller" />
                    <InvoiceParty party="buyer" />
                    <InvoiceParty party="delivery" />
                    <InvoiceReferences />
                    <InvoiceLines className="mt-4" />
                    <InvoiceTotals className="mt-4 ml-auto w-[80mm]" />
                    <InvoicePaymentTerms className="mt-4" />
                    <InvoiceNotes />
                </Page>
            </Document>
        )
        const complete = (
            <InvoiceDocument
                invoice={invoice}
                lang={lang}
                intro="Thank you for your order."
                outro="Kind regards"
            />
        )
        return { name, invoice, document, complete }
    })
}
