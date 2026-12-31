// VAT and units in plain words: `tax: 19`, `tax: 'reverse-charge'` and
// `unit: 'hour'` mean the same as their codes.
import { describe, expect, test } from 'bun:test'
import {
    createInvoice,
    Document,
    type Invoice,
    type InvoiceInput,
    type InvoiceLineInput,
    InvoiceLines,
    type InvoiceTaxInput,
    type InvoiceTaxShorthand,
    InvoiceTotals,
    type InvoiceUnit,
    type InvoiceUnitCode,
    type InvoiceXmlFormat,
    invoiceToXml,
    Page,
    render,
} from '../../index.ts'
import { same } from '../same-bytes.ts'
import { input as complete } from './generated-xml.tsx'
import { invoiceMistakes } from './invoice-mistakes.ts'

const { lines: _lines, ...header } = complete
const item = { name: 'Setup', quantity: 3, unitPrice: 85 }

const formats: readonly InvoiceXmlFormat[] = [
    'factur-x',
    'xrechnung-cii',
    'xrechnung-ubl',
]

const words: InvoiceInput = {
    ...header,
    tax: 19,
    lines: [
        { ...item, unit: 'hour' },
        { ...item, name: 'Manual', unit: 'piece', tax: 7 },
        { ...item, name: 'Service' },
    ],
    charges: [{ amount: 5, reason: 'Shipping', tax: 7 }],
    allowances: [{ amount: 10, tax: 19 }],
}

const standard = { category: 'S', rate: 19 } as const
const reduced = { category: 'S', rate: 7 } as const
const codes: InvoiceInput = {
    ...header,
    tax: standard,
    lines: [
        { ...item, unitCode: 'HUR' },
        { ...item, name: 'Manual', unitCode: 'H87', tax: reduced },
        { ...item, name: 'Service', unitCode: 'C62' },
    ],
    charges: [{ amount: 5, reason: 'Shipping', tax: reduced }],
    allowances: [{ amount: 10, tax: standard }],
}

function documentOf(invoice: Invoice) {
    return (
        <Document
            title="Invoice"
            lang="en"
            eInvoice={{ invoice, profile: 'EN 16931' }}
        >
            <Page className="p-page">
                <InvoiceLines />
                <InvoiceTotals />
            </Page>
        </Document>
    )
}

test('words and codes give the same invoice, XML and PDF', async () => {
    const invoice = createInvoice(words)
    const expected = createInvoice(codes)
    expect(invoice).toEqual(expected)
    expect(invoice.lines[0]).not.toHaveProperty('unit')
    for (const format of formats) {
        expect(invoiceToXml(invoice, { format })).toBe(
            invoiceToXml(expected, { format }),
        )
    }
    const [pdf, expectedPdf] = await Promise.all(
        [invoice, expected].map((each) => render(documentOf(each))),
    )
    expect(same(pdf!, expectedPdf!)).toBe(true)
    // A finished invoice is a valid input itself.
    expect(createInvoice(invoice)).toEqual(invoice)
})

/** What the message says about the `tax` of the invoice. */
function taxMistake(tax: unknown) {
    const { message } = invoiceMistakes({ ...words, tax, lines: [item] })
    return message
}

describe('the VAT', () => {
    test.each<[InvoiceTaxShorthand, InvoiceTaxInput]>([
        [19, standard],
        [8.1, { category: 'S', rate: '8.1' }],
        ['zero-rated', { category: 'Z', rate: 0 }],
        ['exempt', { category: 'E', rate: 0 }],
        ['reverse-charge', { category: 'AE', rate: 0 }],
        ['intra-community-supply', { category: 'K', rate: 0 }],
        ['export', { category: 'G', rate: 0 }],
        ['outside-scope', { category: 'O', rate: 0 }],
    ])('%p stands for its category and rate', (tax, expected) => {
        const [short, long] = [tax, expected].map((value) =>
            createInvoice({ ...header, tax: value, lines: [item] }),
        )
        expect(short).toEqual(long)
        expect(short!.tax).toMatchObject({
            category: expected.category,
            rate: String(expected.rate),
        })
    })

    test('has its reason beside a name', () => {
        const exemptionReason = 'Exempt under section 19 UStG'
        const { tax, taxBreakdown } = createInvoice({
            ...header,
            tax: { category: 'exempt', exemptionReason },
            lines: [item],
        })
        expect(tax).toMatchObject({
            category: 'E',
            rate: '0',
            exemptionReason,
        })
        expect(taxBreakdown).toHaveLength(1)
        // Lines with the same category share the reason.
        const mixed = createInvoice({
            ...header,
            tax: 'exempt',
            lines: [item, { ...item, tax: { category: 'E', exemptionReason } }],
        })
        expect(mixed.taxBreakdown[0]?.tax.exemptionReason).toBe(exemptionReason)
        expect(invoiceToXml(mixed, { format: 'factur-x' })).toContain(
            `<ram:ExemptionReason>${exemptionReason}<`,
        )
    })

    test('of 0 needs its reason', () => {
        expect(taxMistake(0)).toBe(
            'A VAT rate of 0 needs its reason. Use a name instead: "zero-rated", "exempt", "reverse-charge", "intra-community-supply", "export", "outside-scope" (at tax)',
        )
    })

    test('is a percentage', () => {
        expect(taxMistake(0.19)).toBe(
            'The VAT rate is a percentage: 19 instead of 0.19 (at tax)',
        )
        expect(taxMistake(0.077)).toContain('7.7 instead of 0.077')
    })

    test.each<[unknown, string | undefined]>([
        ['reverse charge', '"reverse-charge"'],
        ['Reverse-Charge', '"reverse-charge"'],
        ['reversecharge', '"reverse-charge"'],
        ['exempted', '"exempt"'],
        ['intra-community', '"intra-community-supply"'],
        ['AE', '"reverse-charge"'],
        ['g', '"export"'],
        ['19', '19'],
        ['19 %', '19'],
        ['7,7%', '7.7'],
        ['S', undefined],
        ['tax-free', undefined],
        ['', undefined],
        [true, undefined],
        [null, undefined],
    ])('%p gets a suggestion if one fits', (tax, meant) => {
        const message = taxMistake(tax)
        expect(message).toStartWith(
            'Expected a VAT rate in percent, such as 19, or one of the names "zero-rated", ',
        )
        expect(message).toEndWith(' (at tax)')
        if (meant === undefined) expect(message).not.toContain('Did you mean')
        else expect(message).toContain(`Did you mean ${meant}?`)
    })

    test.each<[unknown, string | undefined]>([
        ['exempted', 'exempt'],
        ['Reverse charge', 'reverse-charge'],
        ['z', 'zero-rated'],
        ['s', 'S'],
        ['19', undefined],
        [19, undefined],
    ])('the category %p gets a suggestion if one fits', (category, meant) => {
        const message = taxMistake({ category, rate: 0 })
        expect(message).toStartWith('Expected one of the VAT categories "S" ')
        expect(message).toEndWith(' (at tax.category)')
        if (meant === undefined) expect(message).not.toContain('Did you mean')
        else expect(message).toContain(`Did you mean "${meant}"?`)
    })

    test('takes no time for a long text', () => {
        const start = performance.now()
        const message = taxMistake(`19${' '.repeat(200_000)}!`)
        expect(message).not.toContain('Did you mean')
        expect(performance.now() - start).toBeLessThan(1000)
    })

    test('has a rate for the standard category', () => {
        expect(taxMistake({ category: 'S' })).toContain(
            'but it is missing (at tax.rate)',
        )
        for (const rate of [-19, Number.NaN, Infinity])
            expect(taxMistake(rate)).toContain('Expected a non-negative number')
        // Only a rate that is left out is 0.
        expect(taxMistake({ category: 'zero-rated', rate: null })).toContain(
            'but got null (at tax.rate)',
        )
    })
})

/** The issue of a line with `changes`. */
function lineMistake(changes: object) {
    const { issues } = invoiceMistakes({
        ...words,
        lines: [{ ...item, ...changes }],
    })
    expect(issues).toHaveLength(1)
    return issues[0]!
}

function lineOf(changes: Partial<InvoiceLineInput>) {
    const lines = [{ ...item, ...changes }]
    return createInvoice({ ...words, lines }).lines[0]!
}

describe('the unit', () => {
    const units: Readonly<Record<InvoiceUnit, InvoiceUnitCode>> = {
        unit: 'C62',
        piece: 'H87',
        set: 'SET',
        pair: 'PR',
        'lump-sum': 'LS',
        second: 'SEC',
        minute: 'MIN',
        hour: 'HUR',
        day: 'DAY',
        week: 'WEE',
        month: 'MON',
        year: 'ANN',
        g: 'GRM',
        kg: 'KGM',
        t: 'TNE',
        mm: 'MMT',
        cm: 'CMT',
        m: 'MTR',
        km: 'KMT',
        m2: 'MTK',
        m3: 'MTQ',
        ml: 'MLT',
        l: 'LTR',
        kWh: 'KWH',
        percent: 'P1',
    }

    test('has one code for each name', () => {
        for (const [unit, unitCode] of Object.entries(units)) {
            expect(lineOf({ unit: unit as InvoiceUnit })).toEqual(
                lineOf({ unitCode }),
            )
        }
        expect(lineOf({}).unitCode).toBe('C62')
        expect(lineOf({ unit: 'hour', unitCode: 'HUR' }).unitCode).toBe('HUR')
    })

    test.each([
        ['hours', '"hour"'],
        ['Hour', '"hour"'],
        ['Std.', '"hour"'],
        ['HUR', '"hour"'],
        ['Stück', '"piece"'],
        ['lump sum', '"lump-sum"'],
        ['m²', '"m2"'],
        ['kwh', '"kWh"'],
        ['mnth', '"month"'],
        ['%', '"percent"'],
        ['NAR', 'unitCode: "NAR"'],
        ['each', 'unitCode: "EA"'],
    ])('%p gets a suggestion', (unit, meant) => {
        const { path, message } = lineMistake({ unit })
        expect(path).toBe('lines[0].unit')
        expect(message).toBe(
            `Expected the name of a unit, such as "hour", but got ${JSON.stringify(unit)}. Did you mean ${meant}?`,
        )
    })

    test('without a likely one lists the names', () => {
        for (const unit of ['dozens', '', 62, null, 'constructor']) {
            const { message } = lineMistake({ unit })
            expect(message).toContain('The names are unit, piece, set, ')
            expect(message).toEndWith('Other units have a unitCode')
        }
    })

    test('cannot have the code of another one', () => {
        expect(lineMistake({ unit: 'hour', unitCode: 'DAY' })).toMatchObject({
            path: 'lines[0].unit',
            message:
                'The unit "hour" has the code "HUR", which is not the unitCode of the line. Set only one of them',
        })
        // For example a line of another invoice with a new unit.
        expect(
            lineMistake({ ...lineOf({ unit: 'day' }), unit: 'hour' }).path,
        ).toBe('lines[0].unit')
    })
})
