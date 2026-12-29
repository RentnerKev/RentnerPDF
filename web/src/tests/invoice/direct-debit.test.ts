// SEPA direct debits: the input, its mistakes, the XML and the text of the page.
import { describe, expect, test } from 'bun:test'
import {
    createInvoice,
    type InvoiceDirectDebitInput,
    type InvoiceInput,
    type InvoiceXmlFormat,
    invoiceToXml,
    readXmlInvoice,
    validateInvoice,
    validateXmlInvoice,
} from '../../index.ts'
import { paymentLines } from '../../invoice/presentation.ts'
import { input } from './generated-xml.tsx'
import { invoiceMistakes, mistakesOf } from './invoice-mistakes.ts'

const formats: readonly InvoiceXmlFormat[] = [
    'factur-x',
    'xrechnung-cii',
    'xrechnung-ubl',
]
const payment: InvoiceDirectDebitInput = {
    meansCode: '59',
    mandateReference: 'M-1042',
    creditorId: 'DE98 ZZZ 09999999999',
    debitedIban: 'DE02 1203 0000 0000 2020 51',
}
const base: InvoiceInput = {
    ...input,
    dueDate: '2026-12-15',
    paymentTerms: undefined,
    payment,
}

/** The payment in the valid XML of an invoice. */
async function written(
    changes: Partial<InvoiceInput>,
    format: InvoiceXmlFormat,
) {
    const xml = invoiceToXml(createInvoice({ ...base, ...changes }), { format })
    expect(await validateXmlInvoice(xml)).toMatchObject({
        status: 'valid',
        findings: [],
    })
    const reading = await readXmlInvoice(xml)
    if (reading.status !== 'ready') throw new Error(reading.status)
    return reading.invoice
}

/** The mistakes in a payment, each with its path. */
function mistakes(value: unknown): string[] {
    return invoiceMistakes({ ...base, payment: value }).issues.map(
        ({ path, message }) => `${path}: ${message}`,
    )
}

/** What a page in `locale` says about the payment. */
function shown(
    changes: Partial<InvoiceInput>,
    locale: string,
    fullDebitedIban?: boolean,
): string[] {
    const invoice = createInvoice({ ...base, ...changes })
    return paymentLines({ invoice, locale }, { fullDebitedIban })
}

describe('a direct debit', () => {
    test.each(formats)('comes back from the XML of %s', async (format) => {
        const invoice = await written(
            { payment: { ...payment, reference: 'PAY-42' } },
            format,
        )
        expect(invoice).toMatchObject({
            seller: { name: { value: input.seller.name } },
            dueDate: { value: '2026-12-15' },
            payment: {
                remittanceInformation: { value: 'PAY-42' },
                directDebit: {
                    mandateReference: { value: 'M-1042' },
                    creditorId: { value: 'DE98ZZZ09999999999' },
                    debitedAccountId: { value: 'DE02120300000000202051' },
                },
            },
        })
        const [means, ...others] = invoice.payment.means
        expect(means?.typeCode?.value).toBe('59')
        expect(means?.creditTransfer).toBeUndefined()
        expect(others).toEqual([])
    })

    test('needs the account of the buyer in XRechnung only', async () => {
        const changes = { payment: { ...payment, debitedIban: undefined } }
        const { directDebit } = (await written(changes, 'factur-x')).payment
        expect(directDebit?.mandateReference?.value).toBe('M-1042')
        expect(directDebit?.debitedAccountId).toBeUndefined()

        const invoice = createInvoice({ ...base, ...changes })
        expect(validateInvoice(invoice, { profile: 'EN 16931' })).toEqual([])
        expect(
            validateInvoice(invoice, { profile: 'XRECHNUNG' }),
        ).toMatchObject([{ rule: 'BR-DE-31', path: 'payment.debitedIban' }])
        expect(
            mistakesOf(() =>
                invoiceToXml(invoice, { format: 'xrechnung-ubl' }),
            ),
        ).toMatchObject({ path: 'payment.debitedIban' })
    })

    test('without a due date keeps its mandate in the XML', async () => {
        const changes = { dueDate: undefined, paymentTerms: 'Collected soon.' }
        for (const format of formats) {
            // eslint-disable-next-line no-await-in-loop -- one reading per format, in order
            const invoice = await written(changes, format)
            expect(invoice.payment.directDebit?.mandateReference?.value).toBe(
                'M-1042',
            )
        }
    })

    test('stays on an invoice that is made from another one', () => {
        const invoice = createInvoice(base)
        const copy: unknown = JSON.parse(JSON.stringify(invoice))
        expect(createInvoice(copy as InvoiceInput)).toEqual(invoice)
        expect(Object.isFrozen(invoice.payment)).toBe(true)
    })
})

describe('the page', () => {
    test('says that the amount will be collected', () => {
        expect(shown({}, 'en')).toEqual([
            'The amount due will be collected by SEPA direct debit on Dec 15, 2026.',
            'Mandate reference: M-1042',
            'Creditor ID: DE98ZZZ09999999999',
            'Debited account: DE02 … 2051',
        ])
        const terms = {
            paymentTerms: 'Ohne Abzug.',
            payment: { ...payment, reference: 'RE-42' },
        }
        expect(shown(terms, 'de-DE', true)).toEqual([
            'Ohne Abzug.',
            'Der Zahlbetrag wird am 15.12.2026 per SEPA-Lastschrift eingezogen.',
            'Mandatsreferenz: M-1042',
            'Gläubiger-ID: DE98ZZZ09999999999',
            'Belastetes Konto: DE02 1203 0000 0000 2020 51',
            'Verwendungszweck: RE-42',
        ])
    })

    test('leaves out the date of an invoice without one', () => {
        const changes = { dueDate: undefined }
        expect(shown(changes, 'en')[0]).toBe(
            'The amount due will be collected by SEPA direct debit.',
        )
        expect(shown(changes, 'de')[0]).toBe(
            'Der Zahlbetrag wird per SEPA-Lastschrift eingezogen.',
        )
    })

    test('does not say so if nothing is collected', () => {
        const { taxInclusive } = createInvoice(base).totals
        for (const changes of [
            { type: 'credit-note' },
            { prepaidAmount: taxInclusive },
            { prepaidAmount: Number(taxInclusive) + 1 },
        ] as const) {
            expect(shown(changes, 'en')[0]).toBe('Due date: Dec 15, 2026')
        }
    })
})

describe('the mistakes', () => {
    test('of a direct debit come together', () => {
        const digits = 'The check digits do not fit this'
        expect(
            mistakes({
                meansCode: '59',
                mandateReference: ' ',
                creditorId: 'DE99ZZZ09999999999',
                debitedIban: 'DE03120300000000202051',
                iban: 'DE02120300000000202051',
            }),
        ).toEqual([
            expect.stringContaining('payment.iban: Unknown field'),
            expect.stringContaining('payment.mandateReference: Expected'),
            `payment.creditorId: ${digits} creditor identifier, so it has a typing error`,
            `payment.debitedIban: ${digits} IBAN, so it has a typing error`,
        ])
        expect(mistakes({ meansCode: '59' })).toEqual([
            'payment.mandateReference: Expected text, but it is missing',
            'payment.creditorId: Expected text, but it is missing',
        ])
    })

    test('name a wrong or missing means of payment', () => {
        const { meansCode: _code, ...untyped } = payment
        expect(mistakes(untyped)).toEqual([
            'payment.meansCode: Expected "59" for a SEPA direct debit, but it is missing',
        ])
        expect(
            mistakes({ meansCode: '49', iban: payment.debitedIban }),
        ).toEqual([
            'payment.meansCode: Expected "58" or "30" for a credit transfer or "59" for a SEPA direct debit, but got "49"',
        ])
        for (const value of [null, 'cash', []])
            expect(mistakes(value)).toEqual([
                expect.stringContaining('payment: Expected an object'),
            ])
    })
})

describe('creditor identifiers', () => {
    test.each([
        'DE98ZZZ09999999999',
        'de98 zzz 0999 9999 999',
        // The creditor can choose the business code.
        'DE98A1B09999999999',
        // Examples of the overview of the European Payments Council.
        'BE68ZZZ0123456789',
        'HU74111A12345676',
        'HU56ZZZE12345676',
        'LU27ZZZ0000000000123456789',
        // A country without a fixed length.
        'GB66ZZZSDDBARC0000007495895019',
    ])('%p passes', (creditorId) => {
        const invoice = createInvoice({
            ...base,
            payment: { ...payment, creditorId },
        })
        expect(invoice.payment?.creditorId).toBe(creditorId.replaceAll(' ', ''))
    })

    test.each([
        ['DE89ZZZ09999999999', 'The check digits do not fit'],
        ['DE98ZZZ0999999999', 'of DE with 18 characters, but it has 17'],
        ['HU74111A123456760', 'of HU with 16 characters, but it has 17'],
        ['DE98ZZZ', 'Expected a SEPA creditor identifier: two letters'],
        ['1234567890', 'Expected a SEPA creditor identifier: two letters'],
        [`GB66ZZZ${'1'.repeat(29)}`, 'Expected a SEPA creditor identifier'],
    ])('%p fails', (creditorId, message) => {
        const [mistake, ...others] = mistakes({ ...payment, creditorId })
        expect(mistake).toStartWith('payment.creditorId: ')
        expect(mistake).toContain(message)
        // It may end up in a log.
        expect(mistake).not.toContain(creditorId)
        expect(others).toEqual([])
    })
})
