// Credit notes and corrected invoices from an invoice.
import { describe, expect, test } from 'bun:test'
import {
    createCorrection,
    createCreditNote,
    createInvoice,
    type Invoice,
    type InvoiceChanges,
    type InvoiceErrorOptions,
    type InvoiceInput,
    type InvoiceXmlFormat,
    invoiceToXml,
    readXmlInvoice,
    validateXmlInvoice,
} from '../../index.ts'
import { eInvoiceSamples } from '../standards/e-invoices.tsx'
import { input, line } from './generated-xml.tsx'
import { mistakesOf } from './invoice-mistakes.ts'

const formats: readonly InvoiceXmlFormat[] = [
    'factur-x',
    'xrechnung-cii',
    'xrechnung-ubl',
]
const invoice = createInvoice({
    ...input,
    deliveryDate: '2026-11-30',
    paymentTerms: 'Pay within 14 days',
    notes: ['Please name the invoice number when you pay.'],
    projectReference: 'PROJECT-7',
    lines: [
        { ...line, allowances: [{ percentage: 10 }] },
        { ...line, name: 'Travel', quantity: 1 },
    ],
    charges: [{ amount: 10, reason: 'Freight' }],
    allowances: [{ amount: 5, reason: 'Discount' }],
    prepaidAmount: 20,
    tax: line.tax,
})
const credited = { number: 'CN-1', issueDate: '2026-12-20' }
const corrected = { number: 'INV-377', issueDate: '2026-12-20' }
const original = { number: 'INV-2026-376', issueDate: '2026-12-01' }

/** The samples that are invoices, which a credit note can be about. */
const samples = eInvoiceSamples()
    .filter((sample) => sample.invoice.type !== 'credit-note')
    .map((sample) => [sample.name, sample.invoice] as const)

async function expectValid(document: Invoice, format: InvoiceXmlFormat) {
    const xml = invoiceToXml(document, { format })
    expect(await validateXmlInvoice(xml)).toMatchObject({
        status: 'valid',
        findings: [],
    })
    const reading = await readXmlInvoice(xml)
    if (reading.status !== 'ready') throw new Error(reading.status)
    return reading.invoice
}

describe('createCreditNote()', () => {
    test('credits the whole invoice and asks for no payment', () => {
        const credit = createCreditNote(invoice, credited)
        expect(credit).toMatchObject({
            ...credited,
            type: 'credit-note',
            precedingInvoices: [original],
            buyer: invoice.buyer,
            seller: invoice.seller,
            deliveryDate: '2026-11-30',
            projectReference: 'PROJECT-7',
            lines: invoice.lines,
            charges: invoice.charges,
            allowances: invoice.allowances,
            paymentTerms: 'Dieser Betrag wird Ihnen gutgeschrieben.',
        })
        expect(credit.dueDate).toBeUndefined()
        expect(credit.payment).toBeUndefined()
        expect(credit.notes ?? []).toEqual([])
        // The prepaid amount goes back as well.
        expect(credit.totals.payableAmount).toBe(invoice.totals.taxInclusive)
    })

    test('credits only the lines that it gets', () => {
        const lines = [{ ...line, quantity: 1 }]
        const credit = createCreditNote(invoice, { ...credited, lines })
        expect(credit.lines).toHaveLength(1)
        expect(credit.charges ?? []).toEqual([])
        expect(credit.allowances ?? []).toEqual([])
        const [first] = invoice.lines
        const one = createCreditNote(invoice, { ...credited, lines: [first!] })
        expect(one.lines).toEqual([first!])

        const allowances = [{ amount: 1, reason: 'Discount' }]
        expect(
            createCreditNote(invoice, { ...credited, lines, allowances })
                .allowances,
        ).toHaveLength(1)
    })

    test.each([
        ['AT', 'Dieser Betrag wird Ihnen gutgeschrieben.'],
        ['LI', 'Dieser Betrag wird Ihnen gutgeschrieben.'],
        ['CH', 'This amount will be credited to you.'],
        ['FR', 'This amount will be credited to you.'],
    ])('writes the terms for a buyer in %s', (countryCode, paymentTerms) => {
        const address = { ...input.buyer.address, countryCode }
        const buyer = { ...input.buyer, address }
        const abroad = createInvoice({ ...input, buyer })
        expect(createCreditNote(abroad, credited).paymentTerms).toBe(
            paymentTerms,
        )
        expect(
            createCreditNote(invoice, { ...credited, buyer }).paymentTerms,
        ).toBe(paymentTerms)
    })

    test('takes every other value from the changes', () => {
        const changes = {
            paymentTerms: 'We transfer the amount.',
            payment: { iban: 'DE02120300000000202051' },
            notes: ['Returned goods'],
            precedingInvoices: [original, { number: 'INV-2026-375' }],
            deliveryDate: undefined,
        }
        const credit = createCreditNote(invoice, { ...credited, ...changes })
        expect(credit).toMatchObject({
            paymentTerms: changes.paymentTerms,
            payment: changes.payment,
            notes: changes.notes,
            precedingInvoices: changes.precedingInvoices,
        })
        expect(credit.deliveryDate).toBeUndefined()
    })

    test.each(formats)('is valid as %s for every sample', async (format) => {
        for (const [, sample] of samples) {
            const credit = createCreditNote(sample, credited)
            // eslint-disable-next-line no-await-in-loop -- short checks, in order
            const read = await expectValid(credit, format)
            expect(read.typeCode?.value).toBe('381')
            expect(read.precedingInvoices[0]?.number?.value).toBe(sample.number)
            // XRechnung asks for payment instructions, also without any.
            expect(
                read.payment.means.map(({ typeCode }) => typeCode?.value),
            ).toEqual(format === 'factur-x' ? [] : ['1'])
        }
    })

    test('keeps an own due date in both syntaxes', async () => {
        const credit = createCreditNote(invoice, {
            ...credited,
            dueDate: '2026-12-31',
        })
        for (const format of formats) {
            // eslint-disable-next-line no-await-in-loop -- short checks, in order
            const read = await expectValid(credit, format)
            expect(read.dueDate?.value).toBe('2026-12-31')
        }
    })
})

describe('createCorrection()', () => {
    test('is the whole invoice again with other values', () => {
        const lines = [{ ...invoice.lines[0]!, quantity: 1 }]
        const correction = createCorrection(invoice, { ...corrected, lines })
        expect(correction).toMatchObject({
            ...corrected,
            type: 'corrected-invoice',
            precedingInvoices: [original],
            payment: invoice.payment,
            paymentTerms: 'Pay within 14 days',
            dueDate: '2026-12-15',
            notes: invoice.notes,
            charges: invoice.charges,
        })
        expect(correction.lines).toHaveLength(1)
        expect(correction.totals.prepaidAmount).toBe('20.00')
        // The percentage counts for the new quantity.
        expect(correction.lines[0]?.netAmount).toBe('72.00')
    })

    test('asks for a transfer with the new number', () => {
        const { iban } = input.payment
        for (const [reference, next] of [
            [input.number, corrected.number],
            ['Customer 7', 'Customer 7'],
        ] as const) {
            const source = createInvoice({
                ...input,
                payment: { iban, reference },
            })
            const { payment } = createCorrection(source, corrected)
            expect(payment).toMatchObject({ iban, reference: next })
        }
    })

    test('replaces the VAT of everything that had the one of the invoice', () => {
        const tax = { category: 'S', rate: 7 } as const
        const mixed = createInvoice({
            ...input,
            tax: line.tax,
            lines: [line, { ...line, tax: { category: 'Z', rate: 0 } }],
            charges: [{ amount: 10, reason: 'Freight' }],
        })
        for (const source of [mixed, JSON.parse(JSON.stringify(mixed))]) {
            const correction = createCorrection(source, { ...corrected, tax })
            expect(correction.lines.map((item) => item.tax.rate)).toEqual([
                '7',
                '0',
            ])
            expect(correction.charges?.[0]?.tax.rate).toBe('7')
        }
    })

    test('knows the VAT of the invoice in every way to write it', () => {
        const lines = [
            { ...line, tax: { category: 'S', rate: '19' } },
            { ...line, tax: { category: 'S', rate: 19 } },
            { ...line, tax: 19 },
            { ...line, tax: undefined },
            { ...line, tax: { category: 'exempt', exemptionReason: 'Care' } },
            { ...line, tax: 7 },
        ].map(({ name, quantity, unitPrice, tax }) => ({
            name,
            quantity,
            unitPrice,
            tax,
        })) as InvoiceInput['lines']
        for (const tax of [19, { category: 'S', rate: '19.0' }] as const) {
            const saved: InvoiceInput = { ...input, tax, lines }
            const finished = createInvoice(saved)
            for (const source of [
                saved,
                finished,
                JSON.parse(JSON.stringify(saved)),
                JSON.parse(JSON.stringify(finished)),
            ]) {
                const correction = createCorrection(source, {
                    ...corrected,
                    tax: 16,
                })
                expect(correction.lines.map((item) => item.tax.rate)).toEqual([
                    '16',
                    '16',
                    '16',
                    '16',
                    '0',
                    '7',
                ])
            }
        }
    })

    test.each(formats)('is valid as %s for every sample', async (format) => {
        for (const [, sample] of samples) {
            const correction = createCorrection(sample, corrected)
            // eslint-disable-next-line no-await-in-loop -- short checks, in order
            const read = await expectValid(correction, format)
            expect(read.typeCode?.value).toBe('384')
            expect(correction.totals).toEqual(sample.totals)
        }
    })
})

describe.each([
    ['createCreditNote()', createCreditNote, credited, 'credit-note'],
    ['createCorrection()', createCorrection, corrected, 'corrected-invoice'],
] as const)('%s', (_name, create, changes, type) => {
    const createAny = create as (
        source: unknown,
        next?: unknown,
        options?: Partial<InvoiceErrorOptions>,
    ) => Invoice | undefined

    test('takes the input of an invoice and leaves it as it is', () => {
        const source: InvoiceInput = structuredClone(input)
        const before = JSON.stringify(source)
        const document = create(source, changes)
        expect(document.precedingInvoices).toEqual([original])
        expect(JSON.stringify(source)).toBe(before)
        expect(Object.isFrozen(document)).toBe(true)

        const text = JSON.stringify(invoice)
        create(invoice, changes)
        expect(JSON.stringify(invoice)).toBe(text)
        // An invoice from a database gives the same document.
        expect(create(JSON.parse(text), changes)).toEqual(
            create(invoice, changes),
        )
    })

    test('names every mistake in the changes', () => {
        const wrong = {
            number: '',
            issueDate: '20.12.2026',
            curency: 'EUR',
        } as unknown as InvoiceChanges
        const { code, issues } = mistakesOf(() => create(invoice, wrong))
        expect(code).toBe('INVOICE_INVALID')
        expect(issues.map(({ path }) => path).toSorted()).toEqual([
            'curency',
            'issueDate',
            'number',
        ])
    })

    test('never takes the number and the date of the invoice', () => {
        for (const nothing of [{}, undefined, null]) {
            const { issues } = mistakesOf(() => createAny(invoice, nothing))
            expect(issues.map(({ path }) => path).toSorted()).toEqual([
                'issueDate',
                'number',
            ])
        }
    })

    test('replaces nothing in the changes, also if it is wrong', () => {
        for (const lines of [undefined, null, []]) {
            const { issues } = mistakesOf(() =>
                createAny(invoice, { ...changes, lines }),
            )
            expect(issues.map(({ path }) => path)).toEqual(['lines'])
        }
        const { issues } = mistakesOf(() =>
            createAny(invoice, { ...changes, precedingInvoices: null }),
        )
        expect(issues.map(({ path }) => path)).toEqual(['precedingInvoices'])
        const unrelated = { ...changes, precedingInvoices: undefined }
        if (type === 'credit-note')
            expect(create(invoice, unrelated).precedingInvoices).toEqual([])
        else
            expect(mistakesOf(() => create(invoice, unrelated)).issues).toEqual(
                [expect.objectContaining({ rule: 'BR-DE-26' })],
            )
    })

    test('needs an object with the changes', () => {
        for (const wrong of [42, 'CN-1', true]) {
            const { issues } = mistakesOf(() => createAny(invoice, wrong))
            expect(issues).toHaveLength(1)
            expect(issues[0]).toMatchObject({
                path: 'changes',
                message: expect.stringContaining(
                    'the number and issueDate of the new document',
                ) as unknown,
            })
            const errors: unknown[] = []
            const options: InvoiceErrorOptions = {
                onError: (error) => {
                    errors.push(error)
                },
            }
            expect(createAny(invoice, wrong, options)).toBeUndefined()
            expect(errors).toHaveLength(1)
        }
    })

    test('has a type of its own', () => {
        expect(createAny(invoice, { ...changes, type })?.type).toBe(type)
        const { issues } = mistakesOf(() =>
            createAny(invoice, { ...changes, type: 'invoice' }),
        )
        expect(issues).toEqual([
            {
                rule: 'INVOICE_INPUT',
                path: 'type',
                message: `Expected "${type}", the default, but got "invoice"`,
            },
        ])
    })

    test('needs an invoice', () => {
        const credit = createCreditNote(invoice, credited)
        for (const [source, message] of [
            [credit, 'but got a credit note'],
            [undefined, 'but it is missing'],
            ['INV-1', 'but got "INV-1"'],
        ] as const) {
            const { path, message: text } = mistakesOf(() =>
                createAny(source, changes),
            )
            expect(path).toBe('invoice')
            expect(text).toContain(message)
        }
    })

    test('gives its mistakes to onError', () => {
        const paths: string[] = []
        const options: InvoiceErrorOptions = {
            onError: ({ issues }) => {
                paths.push(...issues.map(({ path }) => path))
            },
        }
        expect(create(invoice, { ...changes, number: '' }, options)).toBe(
            undefined,
        )
        expect(createAny(undefined, changes, options)).toBeUndefined()
        expect(paths).toEqual(['number', 'invoice'])
        expect(create(invoice, changes, options)?.type).toBe(type)
        expect(paths).toHaveLength(2)
    })
})
