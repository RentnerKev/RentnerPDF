import { expect, test } from 'bun:test'
import { readXmlInvoice } from '../../../../invoice/read-xml-invoice.ts'
import type { XmlInvoice } from '../../../../invoice/Types/xml-invoice.types.ts'
import { invoiceViewModel } from '../../../../react/Components/InvoiceView/invoice-view-model.ts'
import type {
    InvoiceField,
    InvoiceText,
    InvoiceViewModel,
} from '../../../../react/Components/InvoiceView/Types/invoice-view.types.ts'
import { viewerText } from '../../../../react/Components/PdfViewer/viewer-text.ts'
import { fixture } from '../../../fixtures.ts'

const english = viewerText()

async function invoiceOf(xml: string | Uint8Array): Promise<XmlInvoice> {
    const reading = await readXmlInvoice(xml)
    if (reading.status !== 'ready') throw new Error(JSON.stringify(reading))
    return reading.invoice
}

function shown(text: InvoiceText | undefined) {
    return text?.shown
}
function listed(fields: readonly InvoiceField[]) {
    return fields.map(
        ({ label, values }) =>
            `${label}: ${values.map(({ shown: value }) => value).join(' | ')}`,
    )
}

/** What a reader sees in each section. */
function seen(view: InvoiceViewModel) {
    return {
        document: listed(view.document),
        parties: view.parties.map(({ title, fields }) => [
            title,
            ...listed(fields),
        ]),
        delivery: listed(view.delivery),
        references: listed(view.references),
        lines: view.lines.map((line) => ({
            cells: [
                line.id,
                line.name,
                line.quantity,
                line.price,
                line.vat,
                line.netAmount,
            ].map(shown),
            details: listed(line.details),
        })),
        allowanceCharges: view.allowanceCharges.map((row) => [
            row.kind,
            ...[row.reason, row.basis, row.vat, row.amount].map(shown),
        ]),
        taxBreakdown: view.taxBreakdown.map((row) =>
            [
                row.category,
                row.exemption,
                row.rate,
                row.taxableAmount,
                row.taxAmount,
            ].map(shown),
        ),
        totals: listed(view.totals),
        payment: listed(view.payment),
        paymentMeans: view.paymentMeans.map(({ title, fields }) => [
            title,
            ...listed(fields),
        ]),
        notes: listed(view.notes),
    }
}

/** The labels of a list with the original text of their values. */
function originals(fields: readonly InvoiceField[]) {
    return fields.map(({ label, values }) => [
        label,
        values.map(({ original }) => original),
    ])
}

const germany = 'Germany (DE)'

test('shows every section of a credit note with names and formats', async () => {
    const invoice = await invoiceOf(
        fixture('e-invoices/all-fields-credit-note.cii.xml'),
    )
    expect(seen(invoiceViewModel(invoice, english))).toEqual({
        document: [
            'Invoice number: CN-2026-0099',
            'Document type: Credit note (381)',
            'Issue date: Dec 18, 2026',
            'Invoicing period: Nov 1, 2026 – Nov 30, 2026',
            'VAT point date: Dec 15, 2026',
            'VAT point date code: 29',
            'Currency: Euro (EUR)',
            'VAT accounting currency: US Dollar (USD)',
            'Profile: XRECHNUNG',
            'Business process: urn:fdc:peppol.eu:2017:poacc:billing:01:1.0',
            'Syntax: Cross Industry Invoice (CII)',
        ],
        parties: [
            [
                'Seller',
                'Name: Example Seller GmbH',
                'Trading name: Example Seller',
                `Address: Example Street 1 | Building A | Floor 3 | 10115 Berlin | Berlin | ${germany}`,
                'Identifier: SELLER-1 | 4000001000005 (scheme 0088)',
                'VAT ID: DE123456789',
                'Tax number: 11/222/33333',
                'Legal registration: HRB 12345 (scheme 0002)',
                'Legal information: Registered at the local court of Example City',
                'Electronic address: seller@example.com (scheme EM)',
                'Contact: Accounts Receivable | +49 30 1234567 | billing@example.com',
            ],
            [
                'Buyer',
                'Name: Example Buyer AG',
                'Trading name: Example Buyer',
                `Address: Example Road 2 | Hall 5 | Gate 2 | 20095 Hamburg | Hamburg | ${germany}`,
                'Identifier: 4000002000002 (scheme 0088)',
                'VAT ID: DE987654321',
                'Legal registration: HRB 67890 (scheme 0002)',
                'Electronic address: buyer@example.com (scheme EM)',
                'Contact: Purchasing | +49 40 7654321 | purchasing@example.com',
            ],
            [
                'Payee',
                'Name: Example Factoring GmbH',
                'Identifier: PAYEE-3',
                'Legal registration: HRB 24680 (scheme 0002)',
            ],
            [
                "Seller's tax representative",
                'Name: Example Tax Representative Ltd',
                `Address: Example Lane 9 | Suite 1 | Wing B | 80331 Munich | Bavaria | ${germany}`,
                'VAT ID: DE111222333',
            ],
        ],
        delivery: [
            'Deliver to: Example Warehouse',
            'Location: 4000003000009 (scheme 0088)',
            'Delivery date: Nov 30, 2026',
            `Address: Dock Road 5 | Gate 1 | Ramp 3 | 28195 Bremen | Bremen | ${germany}`,
        ],
        references: [
            'Buyer reference: 04011000-12345-34',
            'Project: PROJ-2026-7',
            'Contract: CONTRACT-2026-3',
            'Purchase order: PO-2026-118',
            'Sales order: SO-2026-55',
            'Receiving advice: RA-2026-9',
            'Despatch advice: DA-2026-12',
            'Tender or lot: TENDER-LOT-4',
            'Invoiced object: SUB-9988 (scheme AAG)',
            'Accounting reference: 4711-COST',
            'Preceding invoice: RE-2026-0042 of Dec 1, 2026',
            'Supporting document: SUP-1: Timesheet | https://example.com/timesheet.pdf | timesheet.pdf, application/pdf',
        ],
        lines: [
            {
                cells: [
                    '1',
                    'Network switch',
                    '2 units (C62)',
                    '€100.00',
                    'S 19%',
                    '€195.00',
                ],
                details: [
                    'Description: Managed switch with 24 ports',
                    'Note: Returned in the original packaging.',
                    "Seller's item ID: ART-1001",
                    "Buyer's item ID: B-77",
                    'Standard ID: 4000001234561 (scheme 0160)',
                    'Classification: 43222612 (scheme STI 1.0)',
                    `Country of origin: ${germany}`,
                    'Attribute: Colour: Black',
                    'Invoicing period: Nov 1, 2026 – Nov 30, 2026',
                    'Order line: 10',
                    'Accounting reference: 4711-LINE',
                    'Object identifier: SN-0042 (scheme ABZ)',
                    'Gross price: €110.00',
                    'Price discount: €10.00',
                    'Allowance: €10.00 | Discount (95) | 5% of €200.00',
                    'Charge: €5.00 | Freight (FC) | 2.5% of €200.00',
                ],
            },
            {
                cells: [
                    '2',
                    'Training',
                    '1 hour (HUR)',
                    '€50.00',
                    'E 0%',
                    '€50.00',
                ],
                details: [],
            },
        ],
        allowanceCharges: [
            [
                'Allowance',
                'Loyalty discount (95)',
                '10% of €100.00',
                'S 19%',
                '€10.00',
            ],
            ['Charge', 'Packing (ABL)', '5% of €100.00', 'S 19%', '€5.00'],
        ],
        taxBreakdown: [
            ['Standard rate (S)', undefined, '19%', '€190.00', '€36.10'],
            [
                'Exempt (E)',
                'Exempt from VAT (VATEX-EU-132)',
                '0%',
                '€50.00',
                '€0.00',
            ],
        ],
        totals: [
            'Sum of line net amounts: €245.00',
            'Allowances: €10.00',
            'Charges: €5.00',
            'Total without VAT: €240.00',
            'VAT: €36.10',
            // In its own currency.
            'VAT in accounting currency: $38.00',
            'Total with VAT: €276.10',
            'Paid in advance: €20.00',
            'Rounding: €0.01',
            'Amount due: €256.11',
        ],
        payment: [
            'Payment terms: Payment within 30 days.',
            'Due date: Jan 17, 2027',
            'Payment reference: CN-2026-0099',
            'Mandate reference: MANDATE-2026-1',
            'Creditor ID: DE98ZZZ09999999999',
            'Debited account: DE75 5121 0800 1245 1261 99',
        ],
        paymentMeans: [
            [
                'Payment means 1',
                'Means: SEPA credit transfer (58)',
                'Information: SEPA credit transfer',
                'Account: DE02 1203 0000 0000 2020 51',
                'Account name: Example Seller GmbH',
                'BIC: BYLADEM1001',
            ],
            [
                'Payment means 2',
                'Means: Bank card (48)',
                'Information: Bank card',
                'Card number: ************1234',
                'Card holder: Card Holder',
            ],
            [
                'Payment means 3',
                'Means: SEPA direct debit (59)',
                'Information: SEPA direct debit',
            ],
        ],
        notes: [
            'Note (AAI): Credit for the returned goods.',
            'Note (ADU): Questions: billing@example.com',
        ],
    })
})

test('shows the same credit note in UBL syntax alike', async () => {
    const [cii, ubl] = await Promise.all(
        ['cii', 'ubl'].map(async (syntax) =>
            seen(
                invoiceViewModel(
                    await invoiceOf(
                        fixture(
                            `e-invoices/all-fields-credit-note.${syntax}.xml`,
                        ),
                    ),
                    english,
                ),
            ),
        ),
    )
    // The syntaxes differ in the codes of BT-8, and UBL notes have no subject.
    expect(ubl).toEqual({
        ...cii!,
        document: cii!.document.map((entry) =>
            entry
                .replace('date code: 29', 'date code: 35')
                .replace('Cross Industry Invoice (CII)', 'UBL credit note'),
        ),
        notes: cii!.notes.map((entry) => entry.replace(/ \(\w+\)/, '')),
    })
})

test('keeps the original text of every value', async () => {
    const view = invoiceViewModel(
        await invoiceOf(fixture('e-invoices/all-fields-credit-note.ubl.xml')),
        english,
    )
    expect(originals(view.document).slice(1, 4)).toEqual([
        ['Document type', ['381']],
        ['Issue date', ['2026-12-18']],
        ['Invoicing period', ['2026-11-01 – 2026-11-30']],
    ])
    expect(originals(view.totals).slice(-2)).toEqual([
        ['Rounding', ['0.01 EUR']],
        ['Amount due', ['256.11 EUR']],
    ])
    expect(view.lines[0]?.quantity?.original).toBe('2 C62')
    expect(view.taxBreakdown[1]?.exemption?.original).toBe(
        'Exempt from VAT VATEX-EU-132',
    )
})

/** The references with a file to save, and how many lines they show. */
async function files(xml: string) {
    return invoiceViewModel(await invoiceOf(xml), english).references.flatMap(
        ({ label, values, attachment }) =>
            attachment ? [{ label, lines: values.length, attachment }] : [],
    )
}

test('takes the embedded files with the references', async () => {
    for (const syntax of ['cii', 'ubl']) {
        const xml = new TextDecoder().decode(
            fixture(`e-invoices/all-fields-credit-note.${syntax}.xml`),
        )
        const label = 'Supporting document'
        const attachment = {
            content: 'JVBERi0xLjcK',
            name: 'timesheet.pdf',
            mimeType: 'application/pdf',
        }
        // eslint-disable-next-line no-await-in-loop -- One file after another.
        expect(await files(xml)).toEqual([{ label, lines: 3, attachment }])
        const nameless = xml.replace(' filename="timesheet.pdf"', '')
        // eslint-disable-next-line no-await-in-loop -- One file after another.
        expect(await files(nameless)).toEqual([
            { label, lines: 3, attachment: { ...attachment, name: 'SUP-1' } },
        ])
        const empty = xml.replace('JVBERi0xLjcK', ' ')
        // eslint-disable-next-line no-await-in-loop -- One file after another.
        expect(await files(empty)).toEqual([])
    }
    // A file with nothing to say about itself is still there to save.
    expect(
        await files(`<Invoice xmlns="urn:oasis:names:specification:ubl:schema:xsd:Invoice-2" xmlns:cac="urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2" xmlns:cbc="urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2">
<cac:AdditionalDocumentReference><cac:Attachment><cbc:EmbeddedDocumentBinaryObject>QUJD</cbc:EmbeddedDocumentBinaryObject></cac:Attachment></cac:AdditionalDocumentReference>
</Invoice>`),
    ).toEqual([
        {
            label: 'Supporting document',
            lines: 0,
            attachment: {
                content: 'QUJD',
                name: undefined,
                mimeType: undefined,
            },
        },
    ])
})

test('leaves out what the invoice does not contain', async () => {
    const view = invoiceViewModel(
        await invoiceOf(`<rsm:CrossIndustryInvoice xmlns:rsm="urn:un:unece:uncefact:data:standard:CrossIndustryInvoice:100" xmlns:ram="urn:un:unece:uncefact:data:standard:ReusableAggregateBusinessInformationEntity:100">
<rsm:ExchangedDocument><ram:ID>RE-1</ram:ID><ram:TypeCode></ram:TypeCode></rsm:ExchangedDocument>
<rsm:SupplyChainTradeTransaction><ram:ApplicableHeaderTradeAgreement><ram:BuyerTradeParty><ram:Name> </ram:Name></ram:BuyerTradeParty></ram:ApplicableHeaderTradeAgreement>
<ram:ApplicableHeaderTradeSettlement><ram:InvoiceCurrencyCode>EUR</ram:InvoiceCurrencyCode>
<ram:SpecifiedTradeSettlementHeaderMonetarySummation><ram:DuePayableAmount>12.00</ram:DuePayableAmount></ram:SpecifiedTradeSettlementHeaderMonetarySummation>
</ram:ApplicableHeaderTradeSettlement></rsm:SupplyChainTradeTransaction></rsm:CrossIndustryInvoice>`),
        english,
    )
    expect(seen(view)).toEqual({
        document: [
            'Invoice number: RE-1',
            'Currency: Euro (EUR)',
            'Syntax: Cross Industry Invoice (CII)',
        ],
        parties: [],
        delivery: [],
        references: [],
        lines: [],
        allowanceCharges: [],
        taxBreakdown: [],
        totals: ['Amount due: €12.00'],
        payment: [],
        paymentMeans: [],
        notes: [],
    })
})
