import { expect, test } from 'bun:test'
import {
    createInvoice,
    invoiceToXml,
    RentnerPdfError,
    validateInvoice,
    type InvoiceInput,
    type InvoiceTax,
} from '../../index.ts'

import { invoiceDocument } from '../../invoice/document-symbol.ts'
import { xmlText } from '../../invoice/xml.ts'

const party = {
    name: 'Example Business',
    address: { city: 'Berlin', postalCode: '10115', countryCode: 'DE' },
}

const standard = { category: 'S', rate: '19.00' } satisfies InvoiceTax
const reduced = { category: 'S', rate: '7' } satisfies InvoiceTax

const input = {
    number: 'INV-42',
    issueDate: '2026-12-01',
    dueDate: '2026-12-15',
    currency: 'EUR',
    seller: { ...party, vatId: 'DE123456789' },
    buyer: party,
    lines: [
        {
            name: 'Service',
            quantity: '3',
            unitCode: 'HUR',
            unitPrice: '0.335',
            tax: standard,
        },
        {
            name: 'Book',
            quantity: '2.5',
            unitCode: 'C62',
            unitPrice: '0.0125',
            tax: reduced,
        },
    ],
    allowances: [
        {
            amount: '0.0100',
            tax: { ...standard, rate: '19' },
            reason: 'Discount',
        },
    ],
} satisfies InvoiceInput

test('calculates line rounding and VAT breakdown amounts from exact decimals', () => {
    const invoice = createInvoice(input)
    expect(invoice.lines.map((line) => line.netAmount)).toEqual([
        '1.01',
        '0.03',
    ])
    expect(invoice.taxBreakdown).toMatchObject([
        { tax: { rate: '19' }, taxableAmount: '1.00', taxAmount: '0.19' },
        { tax: { rate: '7' }, taxableAmount: '0.03', taxAmount: '0.00' },
    ])
    expect(invoice.totals).toEqual({
        lineNetAmount: '1.04',
        allowanceTotal: '0.01',
        chargeTotal: '0.00',
        taxExclusive: '1.03',
        taxTotal: '0.19',
        taxInclusive: '1.22',
        prepaidAmount: '0.00',
        payableAmount: '1.22',
    })
    expect(validateInvoice(invoice, { profile: 'EN 16931' })).toEqual([])
})

test('preserves amounts beyond a JavaScript safe integer and snapshots its input', () => {
    const line = {
        name: 'Example',
        quantity: '9007199254740993',
        unitPrice: '0.01',
        unitCode: 'C62',
        tax: { category: 'Z', rate: '0' } satisfies InvoiceTax,
    }
    const invoice = createInvoice({ ...input, lines: [line], allowances: [] })
    line.quantity = '2'
    line.tax.rate = '19'
    expect(invoice.totals.payableAmount).toBe('90071992547409.93')
    expect(invoice.lines[0]).toMatchObject({
        quantity: '9007199254740993',
        tax: { rate: '0' },
    })
    expect(Object.isFrozen(invoice)).toBe(true)
    expect(Object.isFrozen(invoice.lines[0]?.tax)).toBe(true)
    expect(Object.isFrozen(invoice.seller.address)).toBe(true)
})

test('validates each profile against the same invoice', () => {
    const invoice = createInvoice(input)
    const issues = validateInvoice(invoice, { profile: 'XRECHNUNG' })
    expect(issues.map(({ rule, path }) => [rule, path])).toEqual([
        ['BR-DE-1', 'payment'],
        ['BR-DE-2', 'seller.contact'],
        ['BR-DE-15', 'buyerReference'],
        ['PEPPOL-EN16931-R010', 'buyer.electronicAddress'],
        ['PEPPOL-EN16931-R020', 'seller.electronicAddress'],
    ])

    function invalidXml() {
        return invoiceToXml(invoice, { format: 'xrechnung-ubl' })
    }
    expect(invalidXml).toThrow(RentnerPdfError)
    try {
        invalidXml()
    } catch (error) {
        expect(error).toMatchObject({
            code: 'INVOICE_INVALID',
            path: 'payment',
            details: { rule: 'BR-DE-1', validation: 'basic' },
        })
    }
})

test('enforces input shape before computing an invoice', () => {
    expect(() => createInvoice({ ...input, issueDate: '2026-02-29' })).toThrow(
        'Expected a calendar date in YYYY-MM-DD format, such as "2026-12-01", but got "2026-02-29" (at issueDate)',
    )
    expect(() => createInvoice({ ...input, lines: [] })).toThrow(
        RentnerPdfError,
    )
    expect(() =>
        createInvoice({
            ...input,
            allowances: [
                { amount: '0.0101', tax: standard, reason: 'Discount' },
            ],
        }),
    ).toThrow('Expected at most 2 fractional digits (at allowances[0].amount)')
    expect(() =>
        createInvoice({
            ...input,
            allowances: [{ amount: '1.02', tax: standard, reason: 'Discount' }],
        }),
    ).toThrow(
        'Allowance exceeds the net amount in its VAT breakdown (at allowances[0].amount)',
    )
    expect(
        validateInvoice({ ...createInvoice(input) }, { profile: 'EN 16931' }),
    ).toMatchObject([{ rule: 'INVOICE_INPUT', path: 'invoice' }])
})

test('repeated validation returns independent issue objects', () => {
    const invoice = createInvoice(input)
    const options = { profile: 'XRECHNUNG' } as const
    const original = validateInvoice(invoice, options)
    const changed = validateInvoice(invoice, options)
    expect(changed).not.toBe(original)
    expect(changed[0]).not.toBe(original[0])
    Object.assign(changed[0] ?? {}, { message: 'locally edited' })
    expect(validateInvoice(invoice, options)).toEqual(original)
})

test('invoices without a factory identity observe changes to their nested data', () => {
    const invoice = createInvoice(input)
    const seller = { ...invoice.seller }
    const copy = { ...invoice, seller }
    Object.defineProperty(copy, invoiceDocument, {
        value: invoice[invoiceDocument],
    })
    Object.freeze(copy)

    const options = { format: 'factur-x' } as const
    expect(invoiceToXml(copy, options)).toContain(seller.name)
    seller.name = 'Edited seller'
    expect(invoiceToXml(copy, options)).toContain(seller.name)
    seller.vatId = undefined
    expect(() => invoiceToXml(copy, options)).toThrow(
        'Specify a seller identifier',
    )
})

test('escapes XML attribute whitespace and preserves text whitespace in one pass', () => {
    const value = 'A&<>"\'\r\t\n&amp;'
    expect(xmlText('name', value, { code: value })).toBe(
        '<name code="A&amp;&lt;&gt;&quot;&apos;&#13;&#9;&#10;&amp;amp;">' +
            'A&amp;&lt;&gt;&quot;&apos;&#13;\t\n&amp;amp;</name>',
    )
})
