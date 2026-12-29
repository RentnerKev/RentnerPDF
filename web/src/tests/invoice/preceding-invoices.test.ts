// Corrected invoices and the invoices that a document corrects or credits.
import { describe, expect, test } from 'bun:test'
import {
    createInvoice,
    type InvoiceInput,
    type InvoiceXmlFormat,
    invoiceToXml,
    readXmlInvoice,
    validateInvoice,
    validateXmlInvoice,
} from '../../index.ts'
import { input } from './generated-xml.tsx'
import { invoiceMistakes, mistakesOf } from './invoice-mistakes.ts'

const formats: readonly InvoiceXmlFormat[] = [
    'factur-x',
    'xrechnung-cii',
    'xrechnung-ubl',
]
const first = { number: 'INV-41', issueDate: '2026-11-30' }
const second = { number: 'INV-40' }

/** The type and the preceding invoices in the valid XML of an invoice. */
async function written(
    changes: Partial<InvoiceInput>,
    format: InvoiceXmlFormat,
) {
    const xml = invoiceToXml(createInvoice({ ...input, ...changes }), {
        format,
    })
    expect(await validateXmlInvoice(xml)).toMatchObject({
        status: 'valid',
        findings: [],
    })
    const reading = await readXmlInvoice(xml)
    if (reading.status !== 'ready') throw new Error(reading.status)
    const { typeCode, precedingInvoices } = reading.invoice
    return [
        typeCode?.value,
        ...precedingInvoices.map(({ number, issueDate }) => [
            number?.value,
            issueDate?.value,
        ]),
    ]
}

/** The mistakes of a corrected invoice with these preceding invoices. */
function correctionMistakes(precedingInvoices?: unknown): string[] {
    return invoiceMistakes({
        ...input,
        type: 'corrected-invoice',
        precedingInvoices,
    }).issues.map(({ rule, path }) => `${rule} ${path}`)
}

describe('preceding invoices', () => {
    test.each(formats)('come back from the XML of %s', async (format) => {
        const precedingInvoices = [first]
        const types = { invoice: '380', 'credit-note': '381' } as const
        expect(
            await written(
                { type: 'corrected-invoice', precedingInvoices },
                format,
            ),
        ).toEqual(['384', ['INV-41', '2026-11-30']])
        for (const type of ['invoice', 'credit-note'] as const) {
            // eslint-disable-next-line no-await-in-loop -- two short checks, in order
            const read = await written(
                { type, precedingInvoices: [second] },
                format,
            )
            expect(read).toEqual([types[type], ['INV-40', undefined]])
        }
    })

    test('have room for several in UBL only', async () => {
        const changes = { precedingInvoices: [first, second] }
        expect(await written(changes, 'xrechnung-ubl')).toEqual([
            '380',
            ['INV-41', '2026-11-30'],
            ['INV-40', undefined],
        ])
        const invoice = createInvoice({ ...input, ...changes })
        expect(validateInvoice(invoice, { profile: 'XRECHNUNG' })).toEqual([])
        for (const format of ['factur-x', 'xrechnung-cii'] as const) {
            expect(
                mistakesOf(() => invoiceToXml(invoice, { format })),
            ).toMatchObject({
                code: 'INVOICE_INVALID',
                path: 'precedingInvoices',
                message: expect.stringContaining('"xrechnung-ubl"'),
                issues: [{ rule: 'INVOICE_INPUT' }],
            })
        }
    })

    test('are reported in CII together with the basic rules', () => {
        const invoice = createInvoice({
            ...input,
            payment: undefined,
            precedingInvoices: [first, second],
        })
        const { issues, details } = mistakesOf(() =>
            invoiceToXml(invoice, { format: 'xrechnung-cii' }),
        )
        expect(issues.map(({ path }) => path)).toEqual([
            'payment',
            'precedingInvoices',
        ])
        expect(details?.validation).toBe('basic')
    })

    test('are an empty list on an invoice without them', () => {
        const invoice = createInvoice(input)
        expect(invoice.precedingInvoices).toEqual([])
        for (const format of formats) {
            const xml = invoiceToXml(invoice, { format })
            expect(xml).not.toContain('InvoiceReferencedDocument')
            expect(xml).not.toContain('BillingReference')
            expect(xml).not.toContain('qdt')
        }
    })
})

describe('the mistakes of a corrected invoice', () => {
    test('include a missing reference', () => {
        for (const missing of [undefined, []])
            expect(correctionMistakes(missing)).toEqual([
                'BR-DE-26 precedingInvoices',
            ])
        expect(
            createInvoice({ ...input, type: 'credit-note' }).precedingInvoices,
        ).toEqual([])
    })

    test('name each wrong entry', () => {
        expect(
            correctionMistakes([
                { number: ' ', issueDate: '30.11.2026' },
                'INV-40',
                first,
            ]),
        ).toEqual([
            'INVOICE_INPUT precedingInvoices[0].number',
            'INVOICE_INPUT precedingInvoices[0].issueDate',
            'INVOICE_INPUT precedingInvoices[1]',
        ])
        expect(correctionMistakes(first)).toEqual([
            'INVOICE_INPUT precedingInvoices',
        ])
    })

    test('name the types', () => {
        for (const type of ['correction', '384', 'toString', 384, null]) {
            const { path, message } = invoiceMistakes({ ...input, type })
            expect(path).toBe('type')
            expect(message).toContain(
                'Expected "invoice", "credit-note" or "corrected-invoice", but got',
            )
        }
    })
})
