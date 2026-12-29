// Deliveries to other EU countries (K), exports (G) and sales outside the
// scope of VAT (O): what they need, the XML and the text of the page.
import { describe, expect, test } from 'bun:test'
import {
    createInvoice,
    type InvoiceInput,
    type InvoiceProfile,
    type InvoiceTaxCategory,
    type InvoiceTaxInput,
    type InvoiceXmlFormat,
    invoiceToXml,
    readXmlInvoice,
    validateInvoice,
} from '../../index.ts'
import { noteLines } from '../../invoice/presentation.ts'
import { eInvoiceSamples } from '../standards/e-invoices.tsx'
import { invoiceMistakes, mistakesOf } from './invoice-mistakes.ts'

const formats: readonly InvoiceXmlFormat[] = [
    'factur-x',
    'xrechnung-cii',
    'xrechnung-ubl',
]

function sample(name: string) {
    const found = eInvoiceSamples().find((entry) => entry.name === name)
    if (found === undefined) throw new Error(name)
    return found.invoice
}
const samples = {
    K: sample('intra-community-supply'),
    G: sample('export'),
    O: sample('outside-the-scope-of-vat'),
}
type Category = keyof typeof samples

/** The broken basic rules of a sample with `changes`, each with its place. */
function issues(
    category: Category,
    changes: Partial<InvoiceInput>,
    profile: InvoiceProfile = 'EN 16931',
): string[] {
    const invoice = createInvoice({ ...samples[category], ...changes })
    return validateInvoice(invoice, { profile }).map(
        ({ rule, path }) => `${rule} ${path}`,
    )
}

describe('the VAT categories K, G and O', () => {
    test.each([
        ['K', 'VATEX-EU-IC'],
        ['G', 'VATEX-EU-G'],
        ['O', 'VATEX-EU-O'],
    ] as const)('%s has its reason code by default', (category, code) => {
        const { tax, taxBreakdown } = samples[category]
        expect(tax).toMatchObject({ category, exemptionReasonCode: code })
        expect(taxBreakdown).toMatchObject([
            { tax: { exemptionReasonCode: code }, taxAmount: '0.00' },
        ])
        const other = { category, rate: 0, exemptionReasonCode: 'VATEX-EU-AE' }
        const lines = samples[category].lines.map((line) =>
            Object.assign({}, line, { tax: other }),
        )
        const prefix = category === 'K' ? 'IC' : category
        expect(
            issues(category, { lines, charges: [], allowances: [] }),
        ).toEqual(
            lines.map(
                (_, index) =>
                    `BR-${prefix}-10 lines[${index}].tax.exemptionReasonCode`,
            ),
        )
        // The VAT of the invoice is named once, whatever takes it.
        const plain = lines.map((line) =>
            Object.assign({}, line, { tax: undefined }),
        )
        const changes = {
            tax: other,
            lines: plain,
            charges: [],
            allowances: [],
        }
        expect(issues(category, changes)).toEqual([
            `BR-${prefix}-10 tax.exemptionReasonCode`,
        ])
    })

    test('need a rate of zero', () => {
        const [first] = samples.K.lines
        const rules: readonly [InvoiceTaxCategory, string][] = [
            ['K', 'IC'],
            ['G', 'G'],
            ['O', 'O'],
        ]
        for (const [category, prefix] of rules) {
            const tax: InvoiceTaxInput = { category, rate: 7 }
            const lines = [{ ...first!, tax }]
            const changes = { tax, lines, charges: [], allowances: [] }
            expect(issues(category as Category, changes)).toEqual([
                `BR-${prefix}-05 lines[0].tax.rate`,
            ])
        }
    })

    test('an unknown category names those that work', () => {
        const tax = { category: 'L', rate: 7 }
        const { message } = invoiceMistakes({ ...samples.K, tax })
        expect(message).toStartWith(
            'Expected one of the VAT categories "S" (standard rate), "Z" (zero rate), ',
        )
        expect(message).toContain('"O" (outside the scope of VAT), but got "L"')
        for (const category of ['toString', 'k', '', null])
            expect(
                invoiceMistakes({ ...samples.K, tax: { category, rate: 0 } })
                    .issues,
            ).toMatchObject([{ path: 'tax.category' }])
    })
})

describe('an intra-community supply', () => {
    test('names both VAT identifiers, a date and the country', () => {
        const { seller, buyer } = samples.K
        expect(issues('K', {})).toEqual([])
        expect(
            issues('K', {
                seller: {
                    ...seller,
                    vatId: undefined,
                    id: 'S-1',
                    taxRegistrationId: '12/345/67890',
                },
                buyer: { ...buyer, vatId: undefined },
                deliveryDate: undefined,
                delivery: undefined,
            }),
        ).toEqual([
            'BR-IC-02 seller.vatId',
            'BR-IC-02 buyer.vatId',
            'BR-IC-04 seller.vatId',
            'BR-IC-04 buyer.vatId',
            'BR-IC-11 deliveryDate',
            'BR-IC-12 delivery.address',
        ])
    })

    test('can have an invoicing period instead of a date', () => {
        const invoicingPeriod = { start: '2026-11-01', end: '2026-11-30' }
        const changes = { deliveryDate: undefined, invoicingPeriod }
        expect(issues('K', changes, 'XRECHNUNG')).toEqual([])
        const invoice = createInvoice({ ...samples.K, ...changes })
        for (const format of formats)
            expect(invoiceToXml(invoice, { format })).toContain('VATEX-EU-IC')
    })

    test('can stand beside lines with VAT', () => {
        const [first] = samples.K.lines
        const tax = { category: 'S', rate: 19 } as const
        const lines = [first!, { ...first!, id: undefined, tax }]
        expect(issues('K', { lines })).toEqual([])
        const invoice = createInvoice({ ...samples.K, lines })
        for (const format of formats)
            expect(invoiceToXml(invoice, { format })).toContain('VATEX-EU-IC')
    })
})

test('an export needs the VAT identifier of the seller only', () => {
    const { seller } = samples.G
    expect(samples.G.buyer.vatId).toBeUndefined()
    expect(issues('G', {})).toEqual([])
    const taxRegistrationId = '12/345/67890'
    expect(
        issues('G', {
            seller: {
                ...seller,
                id: 'S-1',
                vatId: undefined,
                taxRegistrationId,
            },
        }),
    ).toEqual(['BR-G-02 seller.vatId', 'BR-G-03 seller.vatId'])
})

describe('a sale outside the scope of VAT', () => {
    test('has no VAT identifiers', () => {
        const { seller, buyer } = samples.O
        expect(issues('O', {}, 'XRECHNUNG')).toEqual([])
        expect(
            issues('O', {
                charges: [],
                allowances: [],
                seller: { ...seller, vatId: 'DE123456789' },
                buyer: { ...buyer, vatId: 'DE987654321' },
            }),
        ).toEqual(['BR-O-02 seller.vatId', 'BR-O-02 buyer.vatId'])
    })

    test('excludes every other category', () => {
        const [first] = samples.O.lines
        const tax = { category: 'Z', rate: 0 } as const
        const entry = { amount: 1, reason: 'Shipping', tax }
        const changes = {
            lines: [first!, { ...first!, id: undefined, tax }],
            charges: [entry],
            allowances: [entry],
        }
        expect(issues('O', changes)).toEqual([
            'BR-O-12 lines[1].tax.category',
            'BR-O-14 charges[0].tax.category',
            'BR-O-13 allowances[0].tax.category',
        ])
        const invoice = createInvoice({ ...samples.O, ...changes })
        expect(
            mistakesOf(() => invoiceToXml(invoice, { format: 'factur-x' }))
                .message,
        ).toContain('excludes every other category in the same invoice')
    })

    test('has a rate only in the VAT breakdown of the XML', async () => {
        const xml = formats.map((format) => invoiceToXml(samples.O, { format }))
        const readings = await Promise.all(
            xml.map((text) => readXmlInvoice(text)),
        )
        for (const reading of readings) {
            if (reading.status !== 'ready') throw new Error(reading.status)
            const { lines, allowances, charges, taxBreakdown } = reading.invoice
            for (const { tax } of [...lines, ...allowances, ...charges]) {
                expect(tax?.category?.value).toBe('O')
                expect(tax?.rate).toBeUndefined()
            }
            expect(taxBreakdown[0]?.tax?.rate?.value).toBe('0')
        }
    })
})

describe('the page', () => {
    test.each([
        [
            'K',
            'Steuerfreie innergemeinschaftliche Lieferung',
            'VAT-exempt intra-community supply',
        ],
        [
            'G',
            'Steuerfreie Ausfuhrlieferung',
            'VAT-exempt export outside the EU',
        ],
        ['O', 'Nicht steuerbar', 'Not subject to VAT'],
    ] as const)('says why %s has no VAT', (category, german, english) => {
        const invoice = samples[category]
        const reason = invoice.tax?.exemptionReason
        const others = reason === undefined ? [] : [reason]
        expect(noteLines({ invoice, locale: 'de-DE' })).toEqual([
            german,
            ...others,
        ])
        expect(noteLines({ invoice, locale: 'en' })).toEqual([
            english,
            ...others,
        ])
    })
})
