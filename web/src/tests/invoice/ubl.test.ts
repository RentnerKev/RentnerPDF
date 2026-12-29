// The UBL syntax of XRechnung. The Standards workflow checks the same
// samples with the official validators; these tests check which value
// reaches which element.
import { describe, expect, test } from 'bun:test'
import { createInvoice, invoiceToXml, type Invoice } from '../../index.ts'
import { eInvoiceSamples } from '../standards/e-invoices.tsx'

interface XmlElement {
    readonly name: string
    readonly attributes: string
    readonly children: XmlElement[]
    text: string
}

/** Parses the markup invoiceToXml writes: elements, attributes and text. */
function parse(xml: string): XmlElement {
    const top: XmlElement = {
        name: '',
        attributes: '',
        children: [],
        text: '',
    }
    const open = [top]
    for (const [, closing, name = '', attributes = '', empty, text] of xml
        .replace(/^<\?xml[^>]*\?>\s*/, '')
        .matchAll(/<(\/)?([\w:]+)([^>]*?)(\/)?>|([^<]+)/g)) {
        const parent = open.at(-1)!
        if (text !== undefined) parent.text += text
        else if (closing !== undefined) {
            expect(parent.name).toBe(name)
            open.pop()
        } else {
            const element = {
                name,
                attributes: attributes.trim(),
                children: [],
                text: '',
            }
            parent.children.push(element)
            if (empty === undefined) open.push(element)
        }
    }
    expect(open).toHaveLength(1)
    expect(top.children).toHaveLength(1)
    return top.children[0]!
}

/** The elements at a path below `element`, for example `cac:Item/cbc:Name`. */
function find(element: XmlElement, path: string): XmlElement[] {
    return path
        .split('/')
        .reduce(
            (found, name) =>
                found.flatMap(({ children }) =>
                    children.filter((child) => child.name === name),
                ),
            [element],
        )
}

function texts(element: XmlElement, path: string): string[] {
    return find(element, path).map(({ text }) => text)
}

function ubl(invoice: Invoice): XmlElement {
    return parse(invoiceToXml(invoice, { format: 'xrechnung-ubl' }))
}

function sample(name: string): Invoice {
    const found = eInvoiceSamples().find((item) => item.name === name)
    if (found === undefined) throw new Error(`No sample ${name}`)
    return found.invoice
}

// The sequences of the UBL 2.1 schemas, as far as XRechnung uses them here.
const invoiceSequence = [
    'cbc:CustomizationID',
    'cbc:ProfileID',
    'cbc:ID',
    'cbc:IssueDate',
    'cbc:DueDate',
    'cbc:InvoiceTypeCode',
    'cbc:CreditNoteTypeCode',
    'cbc:Note',
    'cbc:DocumentCurrencyCode',
    'cbc:BuyerReference',
    'cac:InvoicePeriod',
    'cac:OrderReference',
    'cac:BillingReference',
    'cac:DespatchDocumentReference',
    'cac:ContractDocumentReference',
    'cac:AdditionalDocumentReference',
    'cac:ProjectReference',
    'cac:AccountingSupplierParty',
    'cac:AccountingCustomerParty',
    'cac:Delivery',
    'cac:PaymentMeans',
    'cac:PaymentTerms',
    'cac:AllowanceCharge',
    'cac:TaxTotal',
    'cac:LegalMonetaryTotal',
    'cac:InvoiceLine',
    'cac:CreditNoteLine',
]

describe('XRechnung in UBL', () => {
    test.each(eInvoiceSamples().map(({ name, invoice }) => [name, invoice]))(
        'writes %s in schema order with the totals of the invoice',
        (_name, invoice) => {
            const root = ubl(invoice)
            const { totals, lines, currency } = invoice
            const order = root.children.map(({ name }) =>
                invoiceSequence.indexOf(name),
            )
            expect(order).not.toContain(-1)
            expect(order).toEqual(order.toSorted((a, b) => a - b))

            const total = 'cac:LegalMonetaryTotal'
            expect({
                lineNetAmount: texts(root, `${total}/cbc:LineExtensionAmount`),
                taxExclusive: texts(root, `${total}/cbc:TaxExclusiveAmount`),
                taxInclusive: texts(root, `${total}/cbc:TaxInclusiveAmount`),
                payableAmount: texts(root, `${total}/cbc:PayableAmount`),
                taxTotal: texts(root, 'cac:TaxTotal/cbc:TaxAmount'),
            }).toEqual({
                lineNetAmount: [totals.lineNetAmount],
                taxExclusive: [totals.taxExclusive],
                taxInclusive: [totals.taxInclusive],
                payableAmount: [totals.payableAmount],
                taxTotal: [totals.taxTotal],
            })
            expect(find(root, `${total}/cbc:PayableAmount`)).toMatchObject([
                { attributes: `currencyID="${currency}"` },
            ])
            expect(
                root.children.filter(({ name }) => name.endsWith('Line')),
            ).toHaveLength(lines.length)
        },
    )

    test('writes both parties with their addresses, identifiers and contact', () => {
        const root = ubl(sample('multiple-vat-rates'))
        const seller = 'cac:AccountingSupplierParty/cac:Party'
        expect(root.name).toBe('Invoice')
        expect(texts(root, 'cbc:InvoiceTypeCode')).toEqual(['380'])
        expect(find(root, `${seller}/cbc:EndpointID`)).toMatchObject([
            { text: 'seller@example.com', attributes: 'schemeID="EM"' },
        ])
        const address = find(root, `${seller}/cac:PostalAddress`)[0]!
        expect(address.children.map(({ text }) => text)).toEqual([
            'Example Street 1',
            'Berlin',
            '10115',
            '',
        ])
        expect(texts(address, 'cac:Country/cbc:IdentificationCode')).toEqual([
            'DE',
        ])
        expect(
            texts(root, `${seller}/cac:PartyTaxScheme/cbc:CompanyID`),
        ).toEqual(['DE123456789'])
        expect(
            find(root, `${seller}/cac:Contact`)[0]?.children.map(
                ({ text }) => text,
            ),
        ).toEqual([
            'Accounts Receivable',
            '+49 30 12345678',
            'accounts@example.com',
        ])

        const buyer = 'cac:AccountingCustomerParty/cac:Party'
        expect(
            texts(root, `${buyer}/cac:PartyLegalEntity/cbc:RegistrationName`),
        ).toEqual(['Example Buyer'])
        expect(find(root, `${buyer}/cac:Contact`)).toEqual([])
    })

    test('writes one tax subtotal per VAT category and rate', () => {
        const root = ubl(sample('multiple-vat-rates'))
        const subtotals = find(root, 'cac:TaxTotal/cac:TaxSubtotal')
        expect(
            subtotals.map((subtotal) =>
                [
                    'cac:TaxCategory/cbc:ID',
                    'cac:TaxCategory/cbc:Percent',
                    'cbc:TaxableAmount',
                    'cbc:TaxAmount',
                ].flatMap((path) => texts(subtotal, path)),
            ),
        ).toEqual([
            ['S', '19', '103.13', '19.59'],
            ['S', '7', '19.90', '1.39'],
            ['Z', '0', '117.00', '0.00'],
        ])
        const [line] = find(root, 'cac:InvoiceLine')
        expect(find(line!, 'cbc:InvoicedQuantity')).toMatchObject([
            { text: '1.25', attributes: 'unitCode="HUR"' },
        ])
        expect(texts(line!, 'cac:Item/cbc:Name')).toEqual(['Consulting'])
        expect(texts(line!, 'cac:Price/cbc:PriceAmount')).toEqual(['82.5'])
    })

    test('explains why no VAT is charged', () => {
        const category = 'cac:TaxTotal/cac:TaxSubtotal/cac:TaxCategory'
        const reverseCharge = ubl(sample('reverse-charge'))
        expect(
            find(reverseCharge, category)[0]?.children.map(({ text }) => text),
        ).toEqual(['AE', '0', 'VATEX-EU-AE', 'Reverse charge', ''])

        const exempt = ubl(sample('small-business-exemption'))
        const seller = 'cac:AccountingSupplierParty/cac:Party'
        expect(texts(exempt, `${category}/cbc:TaxExemptionReason`)).toEqual([
            'Steuerbefreiung gemäß § 19 UStG',
        ])
        expect(
            texts(exempt, `${seller}/cac:PartyIdentification/cbc:ID`),
        ).toEqual(['SELLER-2026'])
        // A tax number instead of a VAT identifier uses the scheme FC.
        expect(
            texts(exempt, `${seller}/cac:PartyTaxScheme/cac:TaxScheme/cbc:ID`),
        ).toEqual(['FC'])
    })

    test('names the elements of a credit note and keeps its due date', () => {
        const invoice = sample('credit-note')
        const root = ubl(invoice)
        expect(root.name).toBe('CreditNote')
        expect(root.attributes).toContain(
            'xmlns="urn:oasis:names:specification:ubl:schema:xsd:CreditNote-2"',
        )
        expect(texts(root, 'cbc:CreditNoteTypeCode')).toEqual(['381'])
        // A credit note has no due date of its own in UBL.
        expect(find(root, 'cbc:DueDate')).toEqual([])
        expect(texts(root, 'cac:PaymentMeans/cbc:PaymentDueDate')).toEqual([
            invoice.dueDate!,
        ])
        expect(find(root, 'cac:Delivery')).toEqual([])
        expect(texts(root, 'cac:CreditNoteLine/cbc:CreditedQuantity')).toEqual([
            '1.25',
        ])
        expect(find(root, 'cac:InvoiceLine')).toEqual([])
    })

    test('writes allowances, notes and every payment detail', () => {
        const invoice = sample('document-allowance')
        const root = ubl(
            createInvoice({
                ...invoice,
                notes: ['First note', 'Terms & conditions'],
                payment: {
                    meansCode: '30',
                    iban: 'DE02120300000000202051',
                    accountName: 'Example Seller',
                    bic: 'BYLADEM1001',
                    reference: 'PAY-2026-05',
                },
            }),
        )
        expect(texts(root, 'cbc:Note')).toEqual([
            'First note',
            'Terms &amp; conditions',
        ])
        const [allowance] = find(root, 'cac:AllowanceCharge')
        expect(allowance?.children.map(({ text }) => text)).toEqual([
            'false',
            'Volume discount',
            '5.00',
            '',
        ])
        expect(
            texts(root, 'cac:LegalMonetaryTotal/cbc:AllowanceTotalAmount'),
        ).toEqual(['5.00'])

        const [payment] = find(root, 'cac:PaymentMeans')
        expect(texts(payment!, 'cbc:PaymentMeansCode')).toEqual(['30'])
        expect(texts(payment!, 'cbc:PaymentID')).toEqual(['PAY-2026-05'])
        const account = 'cac:PayeeFinancialAccount'
        expect(texts(payment!, `${account}/cbc:ID`)).toEqual([
            'DE02120300000000202051',
        ])
        expect(texts(payment!, `${account}/cbc:Name`)).toEqual([
            'Example Seller',
        ])
        expect(
            texts(payment!, `${account}/cac:FinancialInstitutionBranch/cbc:ID`),
        ).toEqual(['BYLADEM1001'])
        expect(texts(root, 'cac:PaymentTerms/cbc:Note')).toEqual([
            'Pay by the due date.',
        ])
    })

    test('writes the allowances and charges of a line in schema order', () => {
        const root = ubl(sample('allowances-and-charges'))
        const [line] = find(root, 'cac:InvoiceLine')
        expect(line?.children.map(({ name }) => name)).toEqual([
            'cbc:ID',
            'cbc:InvoicedQuantity',
            'cbc:LineExtensionAmount',
            'cac:AllowanceCharge',
            'cac:AllowanceCharge',
            'cac:AllowanceCharge',
            'cac:Item',
            'cac:Price',
        ])
        const entries = find(line!, 'cac:AllowanceCharge').map(({ children }) =>
            Object.fromEntries(children.map(({ name, text }) => [name, text])),
        )
        expect(entries).toEqual([
            {
                'cbc:ChargeIndicator': 'false',
                'cbc:AllowanceChargeReason': 'Loyalty discount',
                'cbc:MultiplierFactorNumeric': '12.5',
                'cbc:Amount': '12.89',
                'cbc:BaseAmount': '103.13',
            },
            {
                'cbc:ChargeIndicator': 'false',
                'cbc:AllowanceChargeReasonCode': '95',
                'cbc:Amount': '3.00',
            },
            {
                'cbc:ChargeIndicator': 'true',
                'cbc:AllowanceChargeReason': 'Weekend work',
                'cbc:MultiplierFactorNumeric': '25',
                'cbc:Amount': '25.78',
                'cbc:BaseAmount': '103.13',
            },
        ])
    })

    test('writes the prepaid amount between the totals', () => {
        const total = 'cac:LegalMonetaryTotal'
        const [totals] = find(ubl(sample('down-payment')), total)
        expect(totals?.children.map(({ name }) => name)).toEqual([
            'cbc:LineExtensionAmount',
            'cbc:TaxExclusiveAmount',
            'cbc:TaxInclusiveAmount',
            'cbc:ChargeTotalAmount',
            'cbc:PrepaidAmount',
            'cbc:PayableAmount',
        ])
    })

    test('rejects an unknown format', () => {
        expect(() =>
            invoiceToXml(sample('credit-note'), {
                format: 'ubl' as 'xrechnung-ubl',
            }),
        ).toThrow('Expected factur-x, xrechnung-cii, or xrechnung-ubl.')
    })
})
