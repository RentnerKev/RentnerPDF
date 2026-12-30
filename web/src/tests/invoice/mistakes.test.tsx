// Every mistake of an invoice in one error, and what the messages suggest.
import { describe, expect, test } from 'bun:test'
import { readFileSync } from 'node:fs'
import {
    createInvoice,
    Document,
    type InvoiceError,
    invoiceToXml,
    Page,
    renderToIrSync,
    RentnerPdfError,
    Text,
    validateInvoice,
} from '../../index.ts'
import { unitCodeGroups } from '../../invoice/unit-codes.generated.ts'
import { unitNames } from '../../invoice/unit-names.ts'
import { input, line } from './generated-xml.tsx'
import { invoiceMistakes, mistakesOf } from './invoice-mistakes.ts'

const {
    contact: _contact,
    electronicAddress: _seller,
    ...seller
} = input.seller
const { electronicAddress: _buyer, ...buyer } = input.buyer
const { buyerReference: _reference, ...rest } = input

/** The message for the first line with other values. */
function lineMistake(changes: object): string {
    return invoiceMistakes({ ...input, lines: [{ ...line, ...changes }] })
        .message
}

function paymentMistake(iban: unknown): string {
    return invoiceMistakes({ ...input, payment: { iban } }).message
}

function currencyInput(currency: string) {
    return { ...input, currency }
}

function countryInput(countryCode: string) {
    const address = { ...input.buyer.address, countryCode }
    return { ...input, buyer: { ...input.buyer, address } }
}

/** A VAT that needs a reason. */
function exempt(exemptionReason: string) {
    return { category: 'E', rate: 0, exemptionReason }
}

/** The codes that the names of all codes of this type suggest. */
function suggested(type: 'region' | 'currency', codes: string[]) {
    const names = new Intl.DisplayNames('en', {
        type,
        fallback: 'none',
    })
    const found = codes.flatMap((code) => {
        const name = names.of(code) ?? code.toLowerCase()
        const { message } = invoiceMistakes(
            type === 'currency' ? currencyInput(name) : countryInput(name),
        )
        return /Did you mean "(\w+)"/.exec(message)?.[1] ?? []
    })
    return [...new Set(found)]
}

describe('basic rules', () => {
    const invoice = createInvoice({ ...rest, seller, buyer })
    const message = `XRechnung requires the seller contact [BR-DE-2] (at seller.contact)
3 more mistakes:
- XRechnung requires a buyer reference [BR-DE-15] (at buyerReference)
- XRechnung requires the buyer electronic address [PEPPOL-EN16931-R010] (at buyer.electronicAddress)
- XRechnung requires the seller electronic address [PEPPOL-EN16931-R020] (at seller.electronicAddress)`

    test('an output names every one that an XRechnung breaks', () => {
        for (const run of [
            () => invoiceToXml(invoice, { format: 'xrechnung-ubl' }),
            () => invoiceToXml(invoice, { format: 'xrechnung-cii' }),
            () =>
                renderToIrSync(
                    <Document eInvoice={{ invoice, profile: 'XRECHNUNG' }}>
                        <Page>
                            <Text>Invoice</Text>
                        </Page>
                    </Document>,
                ),
        ]) {
            const error = mistakesOf(run)
            expect(error).toMatchObject({
                code: 'INVOICE_INVALID',
                message,
                path: 'seller.contact',
                details: { rule: 'BR-DE-2', validation: 'basic' },
            })
            expect(error.issues).toEqual([
                ...validateInvoice(invoice, { profile: 'XRECHNUNG' }),
            ])
        }
    })

    test('a single one adds no list', () => {
        const single = createInvoice({ ...rest })
        const error = mistakesOf(() =>
            invoiceToXml(single, { format: 'xrechnung-ubl' }),
        )
        expect(error.message).toBe(
            'XRechnung requires a buyer reference [BR-DE-15] (at buyerReference)',
        )
        expect(error.issues).toHaveLength(1)
    })
})

describe('createInvoice', () => {
    test('names every wrong value of the input in its order', () => {
        const error = invoiceMistakes({
            number: '',
            issueDate: new Date(Date.UTC(2026, 11, 1)),
            dueDate: '15.12.2026',
            currency: 'Euro',
            type: 'receipt',
            seller: { name: 'Seller', address: { city: 7, postalCode: '1' } },
            payment: { iban: 'DE00120300000000202051', bic: '' },
            tax: { category: 'X', rate: -1 },
            lines: [
                { name: 'A', quantity: '1,5', unitCode: 'Std.', unitPrice: 1 },
                null,
                { id: '1', name: 'B', quantity: 0, unitCode: 'C62' },
            ],
            allowances: [{ amount: 0.125, reason: 'Discount' }],
            notes: ['Thank you.', '\u0000'],
        })
        expect(error.issues.map(({ path }) => path)).toEqual([
            'number',
            'issueDate',
            'dueDate',
            'currency',
            'type',
            'seller.address.city',
            'seller.address.countryCode',
            'buyer',
            'payment.iban',
            'payment.bic',
            'tax.category',
            'tax.rate',
            'lines[0].quantity',
            'lines[0].unitCode',
            'lines[1]',
            'lines[2].quantity',
            'lines[2].unitPrice',
            'lines[2].id',
            'allowances[0].amount',
            'notes[1]',
        ])
        expect(error.path).toBe('number')
        expect(error.details?.rule).toBe('INVOICE_INPUT')
        for (const { path, message } of error.issues.slice(1))
            expect(error.message).toContain(`\n- ${message} (at ${path})`)
    })

    test('blames only the allowance that is too high', () => {
        const amounts = [1000, 1, 161, '160']
        const { issues } = invoiceMistakes({
            ...input,
            tax: line.tax,
            allowances: amounts.map((amount) => ({ amount, reason: 'Gift' })),
        })
        // 160.00 without VAT, and 159.00 after the second one.
        expect(issues.map(({ path }) => path)).toEqual([
            'allowances[0].amount',
            'allowances[2].amount',
            'allowances[3].amount',
        ])
    })

    test('compares the reasons of a VAT also beside a wrong amount', () => {
        const care = exempt('Care')
        const { issues } = invoiceMistakes({
            ...input,
            lines: [
                { ...line, tax: exempt('Education') },
                { ...line, tax: care, quantity: 'two' },
            ],
            allowances: [{ amount: 'ten', tax: care, reason: 'Gift' }],
        })
        expect(issues.map(({ path }) => path)).toEqual([
            'lines[1].quantity',
            'lines[1].tax.exemptionReason',
            'allowances[0].amount',
            'allowances[0].tax.exemptionReason',
        ])
        const tooHigh = { amount: 1000, tax: care, reason: 'Gift' }
        expect(
            invoiceMistakes({
                ...input,
                lines: [{ ...line, tax: exempt('Education') }],
                allowances: [tooHigh],
            }).issues.map(({ path }) => path),
        ).toEqual(['allowances[0].amount', 'allowances[0].tax.exemptionReason'])
    })

    test('rejects null where a value may be missing', () => {
        const optional = [
            'dueDate',
            'deliveryDate',
            'type',
            'payment',
            'tax',
            'charges',
            'allowances',
            'prepaidAmount',
            'buyerReference',
            'paymentTerms',
            'notes',
        ]
        const values = Object.fromEntries(optional.map((name) => [name, null]))
        const { issues } = invoiceMistakes({ ...input, ...values })
        expect(issues.map(({ path }) => path)).toEqual(optional)
    })

    test('has the message that the recipe shows', () => {
        const recipe = readFileSync(
            new URL('../../../../docs/recipes/zugferd.md', import.meta.url),
            'utf8',
        )
        const { message } = invoiceMistakes({
            ...input,
            issueDate: '1.12.2026',
            currency: 'Euro',
            payment: { iban: 'DE00120300000000202051' },
            cashDiscount: 2,
        })
        expect(recipe.replaceAll('\r\n', '\n')).toContain(
            `\`\`\`text\n${message}\n\`\`\`\n`,
        )
    })

    test('gives every mistake to onError and returns no invoice', () => {
        const errors: InvoiceError[] = []
        function onError(error: InvoiceError) {
            errors.push(error)
        }
        const wrong = { ...input, number: '', issueDate: '1.12.2026' }
        expect(createInvoice(wrong, { onError })).toBeUndefined()
        const [error] = errors
        expect(error).toBeInstanceOf(RentnerPdfError)
        expect(error?.issues.map(({ path }) => path)).toEqual([
            'number',
            'issueDate',
        ])
        // The JSON in the details stays for programs that read it.
        expect(JSON.parse(error!.details!.issues!)).toEqual(error!.issues)
        expect(createInvoice(input, { onError })?.number).toBe(input.number)
        expect(errors).toHaveLength(1)
        // As before without a function.
        expect(() => createInvoice(wrong, {})).toThrow(RentnerPdfError)
        expect(() => createInvoice(wrong, { onError: undefined })).toThrow(
            RentnerPdfError,
        )
    })

    test('keeps the message short and every mistake in the list', () => {
        const lines = Array.from({ length: 1000 }, () => ({
            ...line,
            unitCode: 'STD',
        }))
        const { issues, message } = invoiceMistakes({ ...input, lines })
        expect(issues).toHaveLength(1000)
        expect(issues[999]?.path).toBe('lines[999].unitCode')
        expect(message.split('\n')).toHaveLength(22)
        expect(message).toContain('\n999 more mistakes:\n')
        expect(message).toEndWith('\n- 980 more in error.issues')
    })

    test('does not blame an allowance for the amount of a wrong line', () => {
        const allowance = { amount: 1, reason: 'Discount' }
        const { issues } = invoiceMistakes({
            ...input,
            tax: line.tax,
            lines: [{ ...line, quantity: 'two' }],
            allowances: [allowance],
        })
        expect(issues.map(({ path }) => path)).toEqual(['lines[0].quantity'])
    })

    test('fails for anything but an object', () => {
        for (const source of [undefined, null, 'invoice', []]) {
            const error = invoiceMistakes(source as unknown as object)
            expect(error.path).toBe('invoice')
            expect(error.issues).toHaveLength(1)
        }
    })
})

describe('messages', () => {
    test('a date shows the format and what came instead', () => {
        const issueDate = new Date(Date.UTC(2026, 11, 1))
        expect(invoiceMistakes({ ...input, issueDate }).message).toBe(
            'Expected a calendar date in YYYY-MM-DD format, such as "2026-12-01", but got a Date. Its day depends on the time zone, so write the day as text (at issueDate)',
        )
        expect(
            invoiceMistakes({ ...input, issueDate: undefined }).message,
        ).toContain('but it is missing (at issueDate)')
    })

    test.each([
        ['Euro', 'EUR'],
        ['eur', 'EUR'],
        ['€', 'EUR'],
        ['Schweizer Franken', 'CHF'],
        ['British Pound', 'GBP'],
    ])('the currency %p suggests %p', (currency, code) => {
        expect(invoiceMistakes(currencyInput(currency)).message).toBe(
            `Expected an ISO 4217 currency code, such as "EUR", but got "${currency}". Did you mean "${code}"? (at currency)`,
        )
    })

    test.each([
        ['Deutschland', 'DE'],
        ['Germany', 'DE'],
        ['de', 'DE'],
        ['Österreich', 'AT'],
        ['United Kingdom', 'GB'],
    ])('the country %p suggests %p', (countryCode, code) => {
        expect(invoiceMistakes(countryInput(countryCode)).message).toBe(
            `Expected an ISO 3166-1 alpha-2 country code, such as "DE", but got "${countryCode}". Did you mean "${code}"? (at buyer.address.countryCode)`,
        )
    })

    test.each([
        ['Std.', 'HUR'],
        ['STD', 'HUR'],
        ['hour', 'HUR'],
        ['Hours', 'HUR'],
        ['hur', 'HUR'],
        ['Stück', 'H87'],
        ['Stk.', 'H87'],
        ['Tage', 'DAY'],
        ['m²', 'MTK'],
        ['Kilogramm', 'KGM'],
        ['Pauschale', 'LS'],
        ['lump sum', 'LS'],
        ['%', 'P1'],
    ])('the unit %p suggests %p', (unitCode, code) => {
        expect(lineMistake({ unitCode })).toContain(
            `but got "${unitCode}". Did you mean "${code}"? Common codes are "C62" (one)`,
        )
    })

    test('every suggested country and currency passes the full validation', () => {
        const letters = Array.from('ABCDEFGHIJKLMNOPQRSTUVWXYZ')
        const countries = suggested(
            'region',
            letters.flatMap((first) => letters.map((second) => first + second)),
        )
        const currencies = suggested(
            'currency',
            Intl.supportedValuesOf('currency'),
        )
        expect(countries.length).toBeGreaterThan(240)
        expect(currencies.length).toBeGreaterThan(30)
        for (const wrong of ['EU', 'UK', 'XK', 'DEM'])
            expect([...countries, ...currencies]).not.toContain(wrong)
        for (const changed of [
            ...countries.map(countryInput),
            ...currencies.map(currencyInput),
        ])
            invoiceToXml(createInvoice(changed), { format: 'factur-x' })
    })

    test('a value that JavaScript objects inherit suggests nothing', () => {
        for (const name of ['constructor', 'valueOf', '__proto__']) {
            for (const { message } of [
                invoiceMistakes(currencyInput(name)),
                invoiceMistakes(countryInput(name)),
                invoiceMistakes({
                    ...input,
                    lines: [{ ...line, unitCode: name }],
                }),
            ]) {
                expect(message).toContain(`but got "${name}"`)
                expect(message).not.toContain('Did you mean')
            }
        }
    })

    test('an unknown unit names common codes and the list of all', () => {
        for (const unitCode of ['QQQ', 'dozens', '', 62, null]) {
            const message = lineMistake({ unitCode })
            expect(message).not.toContain('Did you mean')
            expect(message).toContain('"HUR" (hour)')
            expect(message).toContain('UNECERec20/ (at lines[0].unitCode)')
        }
    })

    test('a long value is cut', () => {
        const message = lineMistake({ unitCode: 'x'.repeat(500) })
        expect(message).toContain(`"${'x'.repeat(40)}…"`)
        expect(message.length).toBeLessThan(500)
    })
})

describe('unit codes', () => {
    /** Every code of the list, from its groups. */
    const codes = unitCodeGroups
        .split(' ')
        .flatMap((group) =>
            group.length < 3
                ? [group]
                : Array.from(group.slice(2), (end) => group.slice(0, 2) + end),
        )

    test('all of the list pass the full validation of the XML', () => {
        expect(codes).toHaveLength(2162)
        expect(new Set(codes).size).toBe(2162)
        for (const code of Object.keys(unitNames)) expect(codes).toContain(code)
        const invoice = createInvoice({
            ...input,
            tax: line.tax,
            lines: codes.map((unitCode) => ({
                name: 'Item',
                quantity: 1,
                unitCode,
                unitPrice: 1,
            })),
        })
        const xml = invoiceToXml(invoice, { format: 'factur-x' })
        expect(xml).toContain('unitCode="HUR"')
    })
})

describe('IBANs', () => {
    test.each([
        // The examples of the IBAN registry, which belong to nobody.
        'DE89 3704 0044 0532 0130 00',
        'AT61 1904 3002 3457 3201',
        'CH93 0076 2011 6238 5295 7',
        'FR14 2004 1010 0505 0001 3M02 606',
        'GB29 NWBK 6016 1331 9268 19',
        'NL91 ABNA 0417 1643 00',
        'NO93 8601 1117 947',
        'MT84 MALT 0110 0001 2345 MTLC AST0 01S',
        'DE02120300000000202051',
        'de02120300000000202051',
    ])('%p passes', (iban) => {
        const { payment } = createInvoice({ ...input, payment: { iban } })
        expect(payment?.iban).toBe(iban.replaceAll(' ', ''))
    })

    test('wrong check digits fail', () => {
        for (const iban of [
            'DE00120300000000202051',
            'DE02120300000000202015',
            'GB29 NWBK 6016 1331 9268 91',
        ]) {
            const message = paymentMistake(iban)
            expect(message).toBe(
                'The check digits do not fit this IBAN, so it has a typing error (at payment.iban)',
            )
        }
    })

    test('a wrong length for the country fails', () => {
        expect(paymentMistake('DE02 1203 0000 0000 2020 5')).toBe(
            'Expected an IBAN of DE with 22 characters, but it has 21 (at payment.iban)',
        )
        expect(paymentMistake('AT611904300234573201123')).toContain(
            'an IBAN of AT with 20 characters, but it has 23',
        )
    })

    test('another account number fails without its digits', () => {
        for (const iban of ['202051', 'DE-02-1203', '1234567890', 'DE']) {
            const message = paymentMistake(iban)
            expect(message).toStartWith('Expected an IBAN: two letters')
            expect(message).not.toContain(iban === 'DE' ? 'but got' : iban)
        }
        expect(paymentMistake(undefined)).toBe(
            'Expected text, but it is missing (at payment.iban)',
        )
    })
})
