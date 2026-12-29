// What createInvoice() and a document with an invoice find out themselves: the
// VAT of the lines, decimals from numbers and the creation date of the PDF.
import { describe, expect, test } from 'bun:test'
import { createElement as react } from 'react'
import {
    createEngine,
    createInvoice,
    Document,
    type Invoice,
    type InvoiceInput,
    type InvoiceXmlFormat,
    invoiceToXml,
    Page,
    renderToIrSync,
    Text,
    validateInvoice,
} from '../../index.ts'
import * as React from '../../react.ts'
import { renderToMarkup } from '../../react/render.ts'
import { input as complete } from './generated-xml.tsx'

const standard = { category: 'S', rate: 19 } as const
const reduced = { category: 'S', rate: 7 } as const
const { lines: _lines, ...header } = complete

const short: InvoiceInput = {
    ...header,
    tax: standard,
    lines: [
        { name: 'Maintenance', quantity: 1, unitCode: 'C62', unitPrice: 450 },
        { name: 'Setup', quantity: 2.5, unitCode: 'HUR', unitPrice: 85.1 },
        {
            name: 'Manual',
            quantity: 3,
            unitCode: 'H87',
            unitPrice: 0.0125,
            tax: reduced,
        },
    ],
    allowances: [{ amount: 10.5, reason: 'Discount' }],
}

const vat19 = { category: 'S', rate: '19' } as const
const long: InvoiceInput = {
    ...header,
    lines: [
        {
            name: 'Maintenance',
            quantity: '1',
            unitCode: 'C62',
            unitPrice: '450.00',
            tax: vat19,
        },
        {
            name: 'Setup',
            quantity: '2.5',
            unitCode: 'HUR',
            unitPrice: '85.10',
            tax: vat19,
        },
        {
            name: 'Manual',
            quantity: '3',
            unitCode: 'H87',
            unitPrice: '0.0125',
            tax: { category: 'S', rate: '7' },
        },
    ],
    allowances: [{ amount: '10.50', tax: vat19, reason: 'Discount' }],
}

const formats: readonly InvoiceXmlFormat[] = [
    'factur-x',
    'xrechnung-cii',
    'xrechnung-ubl',
]

/** The invoice of one line with `quantity`, or the message of its error. */
function quantityOf(quantity: string | number): string {
    try {
        const line = { name: 'Item', quantity, unitCode: 'C62', unitPrice: 1 }
        const invoice = createInvoice({
            ...header,
            tax: standard,
            lines: [line],
        })
        return invoice.lines[0]?.quantity ?? ''
    } catch (error) {
        return error instanceof Error ? error.message : String(error)
    }
}

function documentOf(invoice: Invoice, creationDate?: string) {
    return (
        <Document
            title="Invoice"
            lang="en"
            creationDate={creationDate}
            eInvoice={{ invoice, profile: 'EN 16931' }}
        >
            <Page>
                <Text>Invoice</Text>
            </Page>
        </Document>
    )
}

test('the short form writes the same XML as the long one', () => {
    const invoice = createInvoice(short)
    const expected = createInvoice(long)
    expect(invoice.lines).toEqual(expected.lines)
    expect(invoice.allowances).toEqual(expected.allowances)
    expect(invoice.taxBreakdown).toEqual(expected.taxBreakdown)
    expect(invoice.totals).toEqual(expected.totals)
    for (const format of formats) {
        expect(invoiceToXml(invoice, { format })).toBe(
            invoiceToXml(expected, { format }),
        )
    }
    // An invoice is a valid input itself.
    expect(createInvoice(invoice)).toEqual(invoice)
})

describe('the VAT of the invoice', () => {
    test('is a decimal string in the result', () => {
        const invoice = createInvoice(short)
        expect(invoice.tax).toMatchObject(vat19)
        expect(Object.isFrozen(invoice.tax)).toBe(true)
        expect(createInvoice(long).tax).toBeUndefined()
    })

    test('missing for a line or an allowance names both places to set it', () => {
        const [line] = short.lines
        if (line === undefined) throw new Error('Expected a line')
        const lines = [{ ...line, tax: reduced }, line]
        expect(() => createInvoice({ ...header, lines })).toThrow(
            'No VAT for lines[1]: set lines[1].tax, or tax of the invoice for every line, allowance and charge without its own (at lines[1].tax)',
        )
        expect(() =>
            createInvoice({ ...long, allowances: [{ amount: 1 }] }),
        ).toThrow('(at allowances[0].tax)')
    })

    test('names itself in the errors about it', () => {
        const zero = createInvoice({ ...short, tax: { ...standard, rate: 0 } })
        const issues = validateInvoice(zero, { profile: 'EN 16931' })
        expect(issues.map(({ rule, path }) => `${rule} ${path}`)).toEqual([
            'BR-S-05 tax.rate',
            'BR-S-06 tax.rate',
        ])
        const exempt = { category: 'E', rate: 0 } as const
        const [first, second] = short.lines
        if (!first || !second) throw new Error('Expected two lines')
        expect(() =>
            createInvoice({
                ...header,
                tax: { ...exempt, exemptionReason: 'Education' },
                lines: [
                    { ...first, tax: { ...exempt, exemptionReason: 'Care' } },
                    second,
                ],
            }),
        ).toThrow(
            'Use one exemption reason per VAT breakdown (at tax.exemptionReason)',
        )
        expect(() =>
            createInvoice({ ...short, tax: { ...standard, rate: -1 } }),
        ).toThrow('(at tax.rate)')
    })
})

describe('numbers', () => {
    test.each([
        [85.1, '85.1'],
        [1, '1'],
        [450, '450'],
        [1200, '1200'],
        [0.05, '0.05'],
        [1.005, '1.005'],
        [1e-7, '0.0000001'],
        [2e-12, '0.000000000002'],
        [1e21, '1000000000000000000000'],
        [123456789012.345, '123456789012.345'],
        [999999999999999, '999999999999999'],
    ])('%p counts with its shortest decimal form', (number, text) => {
        expect(quantityOf(number)).toBe(text)
    })

    test('with up to three decimals all keep their value', () => {
        const wrong: number[] = []
        for (let thousandths = 1; thousandths < 20_000; thousandths += 7) {
            const number = thousandths / 1000
            if (quantityOf(number) !== String(number)) wrong.push(number)
        }
        expect(wrong).toEqual([])
    })

    test.each([
        0.1 + 0.2,
        0.7 + 0.1,
        1.1 * 1.1,
        4.35 * 100,
        1 / 3,
        100 / 7,
        9_007_199_254_740_992,
    ])('%p of a calculation suggests rounding or a string', (number) => {
        expect(quantityOf(number)).toBe(
            `The number ${number} has more than 15 significant digits, like the result of a floating-point calculation. Round it, for example with Number(value.toFixed(2)), or pass a decimal string (at lines[0].quantity)`,
        )
        expect(quantityOf(Number(number.toFixed(2)))).toMatch(
            number > 1e15 ? /significant digits/u : /^\d+(?:\.\d{1,2})?$/u,
        )
    })

    test.each([
        [Number.NaN, 'NaN'],
        [Infinity, 'Infinity'],
        [-Infinity, '-Infinity'],
        [-1, '-1'],
        [-0.5, '-0.5'],
        ['-1', '"-1"'],
        ['1e3', '"1e3"'],
        ['1,5', '"1,5". Use a point as the decimal separator'],
    ])('%p fails', (value, shown) => {
        expect(quantityOf(value)).toBe(
            `Expected a non-negative number or decimal string with at most 24 integer and 12 fractional digits, such as 85.1 or "85.10", but got ${shown} (at lines[0].quantity)`,
        )
    })

    test('keep the limits of decimal strings', () => {
        expect(quantityOf(0)).toContain('Expected a positive quantity')
        expect(quantityOf(2.5e-12)).toContain('12 fractional digits')
        expect(() =>
            createInvoice({
                ...short,
                allowances: [{ amount: 10.005, reason: 'Discount' }],
            }),
        ).toThrow(
            'Expected at most 2 fractional digits (at allowances[0].amount)',
        )
    })
})

describe('the creation date of a document with an invoice', () => {
    const invoice = createInvoice(short)

    test('is midnight UTC of the issue date', async () => {
        const midnight = '2026-12-01T00:00:00Z'
        const { meta } = renderToIrSync(documentOf(invoice))
        expect(meta?.creationDate).toBe(midnight)
        using engine = await createEngine()
        const pdf = Buffer.from(engine.renderSync(documentOf(invoice)))
        for (const document of [
            documentOf(createInvoice(short)),
            documentOf(invoice, midnight),
        ]) {
            expect(pdf.equals(engine.renderSync(document))).toBe(true)
        }
    })

    test('stays the one of the document if it has its own', () => {
        const creationDate = '2026-12-01T09:30:00+01:00'
        const { meta } = renderToIrSync(documentOf(invoice, creationDate))
        expect(meta?.creationDate).toBe(creationDate)
    })

    test('is the same in React', async () => {
        const { markup } = await renderToMarkup(
            react(
                React.Document,
                { eInvoice: { invoice, profile: 'EN 16931' } },
                react(React.Page, {}, react(React.Text, {}, 'Invoice')),
            ),
        )
        expect(new TextDecoder().decode(markup)).toContain(
            '2026-12-01T00:00:00Z',
        )
    })

    test('is missing without an invoice', () => {
        const ir = renderToIrSync(
            <Document title="Letter">
                <Page>
                    <Text>Letter</Text>
                </Page>
            </Document>,
        )
        expect(ir.meta?.creationDate).toBeUndefined()
    })
})
