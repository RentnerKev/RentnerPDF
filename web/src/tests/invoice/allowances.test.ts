// Prepaid amounts, and the allowances and charges of the invoice and its lines.
import { describe, expect, test } from 'bun:test'
import {
    createInvoice,
    type InvoiceDecimalInput,
    type InvoiceInput,
    type InvoiceLineInput,
    invoiceToXml,
    validateInvoice,
} from '../../index.ts'
import { input, line } from './generated-xml.tsx'
import { invoiceMistakes } from './invoice-mistakes.ts'

const standard = line.tax
const reduced = { category: 'S', rate: '7' } as const
const formats = ['factur-x', 'xrechnung-cii', 'xrechnung-ubl'] as const

/** An invoice of one line that costs `unitPrice`. */
function oneLine(
    unitPrice: InvoiceDecimalInput,
    changes: Partial<InvoiceLineInput>,
) {
    const lines = [{ ...line, quantity: 1, unitPrice, ...changes }]
    const [first] = createInvoice({ ...input, lines }).lines
    if (first === undefined) throw new Error('Expected a line')
    return first
}

/** The paths of the mistakes in an input with one line of 100.00. */
function mistakePaths(changes: object, ofLine: object = {}): string[] {
    const lines = [{ ...line, quantity: 1, unitPrice: 100, ...ofLine }]
    return invoiceMistakes({ ...input, lines, ...changes }).issues.map(
        ({ path }) => path,
    )
}

describe('a line', () => {
    test('costs its quantity times its price, plus charges, minus allowances', () => {
        const [first] = createInvoice({
            ...input,
            lines: [
                {
                    ...line,
                    quantity: 3,
                    unitPrice: 85,
                    charges: [{ amount: 12.5, reason: 'Express' }],
                    allowances: [
                        { percentage: 10, reason: 'Loyalty' },
                        { amount: '4' },
                    ],
                },
            ],
        }).lines
        expect(first).toMatchObject({
            netAmount: '238.00',
            charges: [{ amount: '12.50', reason: 'Express' }],
            allowances: [
                {
                    amount: '25.50',
                    percentage: '10',
                    baseAmount: '255.00',
                    reason: 'Loyalty',
                },
                { amount: '4.00', reasonCode: '95' },
            ],
        })
    })

    test.each([
        // Half a cent rounds up, as in the other amounts.
        [0.05, 10, '0.01', '0.04'],
        [0.04, 10, '0.00', '0.04'],
        [33.33, '33.333', '11.11', '22.22'],
        [99.99, 12.5, '12.50', '87.49'],
        [100, 0, '0.00', '100.00'],
        [100, 100, '100.00', '0.00'],
        // The base is the rounded amount of the line, as the XML has it.
        ['0.0149', 50, '0.01', '0.00'],
        ['90071992547409.93', 50, '45035996273704.97', '45035996273704.96'],
    ])('of %p minus %p percent', (price, percentage, amount, net) => {
        const { allowances, netAmount } = oneLine(price, {
            allowances: [{ percentage }],
        })
        expect(allowances[0]?.amount).toBe(amount)
        expect(netAmount).toBe(net)
    })

    test('takes every percentage of the same amount', () => {
        const entries = [{ percentage: 10 }, { percentage: 10 }]
        expect(oneLine(100, { allowances: entries }).netAmount).toBe('80.00')
        const charges = [{ percentage: 50, reason: 'Night work' }]
        expect(oneLine(100, { allowances: entries, charges })).toMatchObject({
            netAmount: '130.00',
            allowances: [{ baseAmount: '100.00' }, { baseAmount: '100.00' }],
            charges: [{ amount: '50.00', baseAmount: '100.00' }],
        })
    })

    test('has frozen lists, also without any entry', () => {
        const plain = oneLine(100, {})
        expect(plain).toMatchObject({ allowances: [], charges: [] })
        for (const item of [plain, oneLine(1, { allowances: [{ amount: 1 }] })])
            for (const list of [
                item.allowances,
                item.charges,
                ...item.allowances,
            ])
                expect(Object.isFrozen(list)).toBe(true)
    })

    test('cannot cost less than nothing', () => {
        const allowances = [
            { amount: 60 },
            { percentage: 41 },
            { amount: 40.01 },
            { amount: 40 },
        ]
        // The ones that are too high do not count for the next.
        expect(mistakePaths({}, { allowances })).toEqual([
            'lines[0].allowances[1].percentage',
            'lines[0].allowances[2].amount',
        ])
        const charges = [{ amount: 1, reason: 'Express' }]
        expect(
            oneLine(100, { charges, allowances: [{ amount: 101 }] }).netAmount,
        ).toBe('0.00')
    })

    test('needs either an amount or a percentage', () => {
        const { issues } = invoiceMistakes({
            ...input,
            lines: [
                {
                    ...line,
                    allowances: [{}, { amount: 1, percentage: 10 }],
                    charges: [{ reason: 'Express' }],
                },
            ],
        })
        expect(issues.map(({ path }) => path)).toEqual([
            'lines[0].charges[0]',
            'lines[0].allowances[0]',
            'lines[0].allowances[1].amount',
        ])
        expect(issues[1]?.message).toBe(
            'Expected an amount or a percentage, such as { amount: 5 } or { percentage: 10 }',
        )
        expect(issues[2]?.message).toStartWith(
            'Expected an amount or a percentage, not both',
        )
    })
})

test('a base of its own is a mistake, because the line has it', () => {
    const base = { baseAmount: 200 }
    const allowances = [
        { percentage: 10, ...base },
        { amount: 5, ...base },
    ]
    expect(mistakePaths({}, { allowances })).toEqual([
        'lines[0].allowances[0].baseAmount',
        'lines[0].allowances[1].baseAmount',
    ])
})

describe('the mistakes', () => {
    test('all come at once', () => {
        const { issues } = invoiceMistakes({
            ...input,
            lines: [
                {
                    ...line,
                    quantity: 'two',
                    tax: { category: 'S' },
                    charges: [null, { amount: -1, reason: 'Express' }],
                    allowances: [
                        { percent: 10 },
                        { percentage: '10 %', reason: '' },
                        { amount: 0.005 },
                    ],
                },
            ],
            charges: 'Shipping',
            allowances: [{ percentage: 10 }],
            prepaidAmount: '50,00',
        })
        expect(issues.map(({ path }) => path)).toEqual([
            'lines[0].quantity',
            'lines[0].tax.rate',
            'lines[0].charges[0]',
            'lines[0].charges[1].amount',
            'lines[0].allowances[0].percent',
            'lines[0].allowances[0]',
            'lines[0].allowances[1].percentage',
            'lines[0].allowances[1].reason',
            'lines[0].allowances[2].amount',
            'charges',
            'allowances[0].percentage',
            'allowances[0].amount',
            'allowances[0].tax',
            'prepaidAmount',
        ])
        expect(issues[4]?.message).toBe(
            'Unknown field. Did you mean "percentage"?',
        )
    })

    test('do not blame an allowance for a wrong charge', () => {
        const allowances = [{ amount: 150, tax: standard }]
        const charges = [{ amount: 'x', tax: standard, reason: 'Shipping' }]
        expect(mistakePaths({ allowances, charges })).toEqual([
            'charges[0].amount',
        ])
        expect(
            mistakePaths(
                {},
                {
                    allowances: [{ amount: 150 }],
                    charges: [{ amount: 'x', reason: 'Express' }],
                },
            ),
        ).toEqual(['lines[0].charges[0].amount'])
        // Nor for one of its line.
        expect(
            mistakePaths({ allowances }, { allowances: [{ amount: 'x' }] }),
        ).toEqual(['lines[0].allowances[0].amount'])
    })
})

describe('the whole invoice', () => {
    const lines = [
        { ...line, quantity: 1, unitPrice: 100 },
        { ...line, quantity: 1, unitPrice: 50, tax: reduced },
    ]

    test('adds each charge to the VAT breakdown of its rate', () => {
        const invoice = createInvoice({
            ...input,
            tax: standard,
            lines,
            charges: [
                { amount: 6.9, reason: 'Shipping' },
                { amount: 3.1, reasonCode: 'FC', tax: reduced },
                {
                    amount: 5,
                    reason: 'Deposit',
                    tax: { category: 'Z', rate: 0 },
                },
            ],
            allowances: [{ amount: 106.9 }],
        })
        expect(invoice.taxBreakdown).toMatchObject([
            { tax: standard, taxableAmount: '0.00', taxAmount: '0.00' },
            { tax: reduced, taxableAmount: '53.10', taxAmount: '3.72' },
            { tax: { category: 'Z' }, taxableAmount: '5.00' },
        ])
        expect(invoice.totals).toEqual({
            lineNetAmount: '150.00',
            allowanceTotal: '106.90',
            chargeTotal: '15.00',
            taxExclusive: '58.10',
            taxTotal: '3.72',
            taxInclusive: '61.82',
            prepaidAmount: '0.00',
            payableAmount: '61.82',
        })
        expect(invoice.allowances[0]).toMatchObject({ reasonCode: '95' })
        expect(invoice.charges[1]).toEqual({
            amount: '3.10',
            tax: { ...reduced },
            reasonCode: 'FC',
        })
    })

    test.each([
        [50, '50.00', '69.00'],
        ['119', '119.00', '0.00'],
        [119.01, '119.01', '-0.01'],
        [200, '200.00', '-81.00'],
        [0, '0.00', '119.00'],
    ])('subtracts the prepaid amount of %p', (amount, prepaid, due) => {
        const invoice = createInvoice({
            ...input,
            lines: lines.slice(0, 1),
            prepaidAmount: amount,
        })
        expect(invoice.prepaidAmount).toBe(prepaid)
        expect(invoice.totals).toMatchObject({
            // It has no influence on the VAT.
            taxTotal: '19.00',
            taxInclusive: '119.00',
            prepaidAmount: prepaid,
            payableAmount: due,
        })
        for (const format of formats)
            expect(invoiceToXml(invoice, { format })).toContain(`>${due}<`)
    })

    test('needs no due date when nothing is left to pay', () => {
        const paid = { ...input, dueDate: undefined, lines: lines.slice(0, 1) }
        for (const prepaidAmount of [119, 120])
            expect(
                validateInvoice(createInvoice({ ...paid, prepaidAmount }), {
                    profile: 'XRECHNUNG',
                }),
            ).toEqual([])
        expect(
            validateInvoice(createInvoice({ ...paid, prepaidAmount: 118.99 }), {
                profile: 'XRECHNUNG',
            }),
        ).toMatchObject([{ rule: 'BR-CO-25', path: 'dueDate' }])
    })
})

describe('a finished invoice with all of them', () => {
    const invoice = createInvoice({
        ...input,
        tax: standard,
        lines: [
            {
                ...line,
                allowances: [{ percentage: 12.5 }, { amount: 2 }],
                charges: [{ percentage: 5, reason: 'Express' }],
            },
        ],
        charges: [{ amount: 6.9, reason: 'Shipping' }],
        allowances: [{ amount: 3 }],
        prepaidAmount: 50,
    })
    const stored = JSON.parse(JSON.stringify(invoice)) as InvoiceInput

    test('is the input of an equal one', () => {
        expect(createInvoice(invoice)).toEqual(invoice)
        expect(createInvoice(stored)).toEqual(invoice)
    })

    test('calculates percentages again for other quantities', () => {
        const [first] = stored.lines
        if (first === undefined) throw new Error('Expected a line')
        const part = createInvoice({
            ...stored,
            type: 'credit-note',
            lines: [{ ...first, quantity: 1 }],
        })
        expect(part.lines[0]).toMatchObject({
            allowances: [
                { amount: '10.00', percentage: '12.5', baseAmount: '80.00' },
                { amount: '2.00' },
            ],
            charges: [{ amount: '4.00', baseAmount: '80.00' }],
            netAmount: '72.00',
        })
    })
})
