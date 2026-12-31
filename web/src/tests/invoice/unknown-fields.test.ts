// Fields that createInvoice() does not know: their values would be missing on
// the invoice without a word.
import { describe, expect, test } from 'bun:test'
import { createInvoice, type InvoiceInput, invoiceToXml } from '../../index.ts'
import { input, line } from './generated-xml.tsx'
import { invoiceMistakes } from './invoice-mistakes.ts'

const payment = { iban: 'DE02120300000000202051' }
const allowance = { amount: 1, reason: 'Discount', tax: line.tax }

/** The paths of the unknown fields in a changed input. */
function pathsOf(changes: object): string[] {
    const { issues } = invoiceMistakes({ ...input, ...changes })
    for (const { rule, message } of issues) {
        expect(rule).toBe('INVOICE_INPUT')
        expect(message).toStartWith('Unknown field')
    }
    return issues.map(({ path }) => path)
}

/** The field that the message for `name` suggests, if any. */
function suggestionFor(name: string, changes: (field: object) => object) {
    const { message } = invoiceMistakes({
        ...input,
        ...changes({ [name]: 'x' }),
    })
    return /Did you mean "(\w+)"\?/.exec(message)?.[1]
}

describe('an unknown field', () => {
    test('fails and says why', () => {
        const error = invoiceMistakes({ ...input, cashDiscount: 2 })
        expect(error).toMatchObject({
            code: 'INVOICE_INVALID',
            message:
                'Unknown field, which createInvoice() would leave out (at cashDiscount)',
            path: 'cashDiscount',
            details: { rule: 'INVOICE_INPUT' },
        })
        expect(error.issues).toHaveLength(1)
    })

    test('is found in every object of the input', () => {
        const extra = { extra: 1 }
        const { seller, buyer } = input
        expect(
            pathsOf({
                ...extra,
                seller: {
                    ...seller,
                    ...extra,
                    address: { ...seller.address, ...extra },
                    electronicAddress: { id: 'a', scheme: 'EM', ...extra },
                    contact: {
                        name: 'Sales',
                        telephone: '+49 30 0',
                        email: 'sales@example.com',
                        ...extra,
                    },
                },
                buyer: {
                    ...buyer,
                    ...extra,
                    address: { ...buyer.address, ...extra },
                },
                payment: { ...payment, ...extra },
                delivery: { address: buyer.address, ...extra },
                invoicingPeriod: { start: '2026-12-01', ...extra },
                precedingInvoices: [{ number: 'INV-1', ...extra }],
                tax: { ...line.tax, ...extra },
                lines: [
                    line,
                    {
                        ...line,
                        ...extra,
                        tax: { ...line.tax, ...extra },
                        period: { start: '2026-12-01', ...extra },
                        standardId: { id: '1', scheme: '0160', ...extra },
                        allowances: [{ percentage: 1, ...extra }],
                        charges: [{ amount: 1, reason: 'Express', ...extra }],
                    },
                ],
                allowances: [
                    { ...allowance, ...extra, tax: { ...line.tax, ...extra } },
                ],
                charges: [{ ...allowance, ...extra }],
            }).toSorted(),
        ).toEqual(
            [
                'extra',
                'seller.extra',
                'seller.address.extra',
                'seller.electronicAddress.extra',
                'seller.contact.extra',
                'buyer.extra',
                'buyer.address.extra',
                'payment.extra',
                'delivery.extra',
                'invoicingPeriod.extra',
                'precedingInvoices[0].extra',
                'tax.extra',
                'lines[1].extra',
                'lines[1].tax.extra',
                'lines[1].period.extra',
                'lines[1].standardId.extra',
                'lines[1].allowances[0].extra',
                'lines[1].charges[0].extra',
                'allowances[0].extra',
                'allowances[0].tax.extra',
                'charges[0].extra',
            ].toSorted(),
        )
    })

    test('comes with the other mistakes of the input', () => {
        const { issues } = invoiceMistakes({
            ...input,
            currency: 'Euro',
            lines: [{ ...line, discount: 10, quantity: 'two' }],
        })
        expect(issues.map(({ path }) => path)).toEqual([
            'currency',
            'lines[0].discount',
            'lines[0].quantity',
        ])
    })

    test('counts with any value but undefined', () => {
        for (const value of [null, 0, '', false, [], {}])
            expect(pathsOf({ discount: value })).toEqual(['discount'])
        const extra = { discount: undefined }
        expect(
            createInvoice({
                ...input,
                ...extra,
                lines: [{ ...line, ...extra }],
            }).lines,
        ).toHaveLength(1)
    })

    test('counts when an object inherits it', () => {
        const row = Object.assign(Object.create({ discount: 10 }), line)
        expect(pathsOf({ lines: [row] })).toEqual(['lines[0].discount'])
    })

    test('is reported when its getter throws', () => {
        const row = Object.defineProperty({ ...line }, 'customer', {
            enumerable: true,
            get() {
                throw new Error('Not loaded')
            },
        })
        expect(pathsOf({ lines: [row], note: 'x' })).toEqual([
            'note',
            'lines[0].customer',
        ])
    })

    test('has a path for any name', () => {
        const names = {
            größe: 'größe',
            'unit price': '["unit price"]',
            '2': '["2"]',
            '': '[""]',
            'a\nb': String.raw`["a\nb"]`,
        }
        for (const [name, path] of Object.entries(names)) {
            expect(pathsOf({ [name]: 1 })).toEqual([path])
            expect(pathsOf({ lines: [{ ...line, [name]: 1 }] })).toEqual([
                path.startsWith('[') ? `lines[0]${path}` : `lines[0].${path}`,
            ])
        }
        const [long = ''] = pathsOf({ ['x'.repeat(5000)]: 1 })
        expect(long).toBe(`["${'x'.repeat(64)}"]`)
        const parsed: object = JSON.parse('{ "__proto__": { "number": "1" } }')
        const source = Object.defineProperties(
            { ...input },
            Object.getOwnPropertyDescriptors(parsed),
        )
        expect(invoiceMistakes(source).path).toBe('__proto__')
    })
})

function inLine(field: object): object {
    return { lines: [{ ...line, ...field }] }
}

/** An address of the buyer without its postal code. */
function inAddress(field: object): object {
    const { postalCode: _code, ...address } = input.buyer.address
    return { buyer: { ...input.buyer, address: { ...address, ...field } } }
}

describe('suggestions', () => {
    test.each([
        ['dueDat', 'dueDate'],
        ['due_date', 'dueDate'],
        ['DueDate', 'dueDate'],
        ['note', 'notes'],
        ['allowance', 'allowances'],
        ['prepaid', 'prepaidAmount'],
        ['paymentTerm', 'paymentTerms'],
    ])('%p on the invoice means %p', (name, field) => {
        const { dueDate: _due, ...rest } = input
        const { message } = invoiceMistakes({ ...rest, [name]: 'x' })
        expect(message).toBe(
            `Unknown field. Did you mean "${field}"? (at ${name})`,
        )
    })

    test('name a missing field of the same object', () => {
        expect(suggestionFor('postcode', inAddress)).toBe('postalCode')
        expect(suggestionFor('dueDate', inAddress)).toBeUndefined()
    })

    test('name the longest field that fits', () => {
        const { unitCode: _code, unitPrice: _price, ...rest } = line
        function named(name: string) {
            const { message } = invoiceMistakes({
                ...input,
                lines: [{ ...rest, [name]: 'x' }],
            })
            return /Did you mean "(\w+)"\?/u.exec(message)?.[1]
        }
        expect(named('unitprice')).toBe('unitPrice')
        expect(named('unitcode')).toBe('unitCode')
        expect(named('units')).toBe('unit')
        const { message } = invoiceMistakes({
            ...input,
            tax: { category: 'exempt', exemptionreason: 'Training' },
        })
        expect(message).toContain('Did you mean "exemptionReason"?')
    })

    test('do not name a field that is there as well', () => {
        // The gross price must not take the place of the net one.
        expect(suggestionFor('unitPriceGross', inLine)).toBeUndefined()
        expect(suggestionFor('names', inLine)).toBeUndefined()
    })
})

describe('a finished invoice', () => {
    const invoice = createInvoice({ ...input, allowances: [allowance] })

    test('is the input of its credit note', () => {
        const number = 'GS-2026-0001'
        const credit = createInvoice({
            ...invoice,
            number,
            type: 'credit-note',
        })
        expect(credit.totals).toEqual(invoice.totals)
        expect(invoiceToXml(credit, { format: 'factur-x' })).toContain(
            '<ram:TypeCode>381</ram:TypeCode>',
        )
    })

    test('gets new amounts for other lines', () => {
        const [first] = invoice.lines
        if (first === undefined) throw new Error('Expected a line')
        const single = createInvoice({
            ...invoice,
            allowances: [],
            lines: [{ ...first, quantity: 1, unitPrice: 10 }],
        })
        expect(single.lines[0]?.netAmount).toBe('10.00')
        expect(single.totals.lineNetAmount).toBe('10.00')
    })

    test('comes back from JSON', () => {
        const stored = JSON.parse(JSON.stringify(invoice)) as InvoiceInput
        expect(createInvoice(stored).totals).toEqual(invoice.totals)
    })
})
