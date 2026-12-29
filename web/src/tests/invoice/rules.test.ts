// Which rule an invoice breaks and where. The reference validators check the
// written documents; these tests cover what the package reports by itself.
import { describe, expect, test } from 'bun:test'
import {
    createInvoice,
    validateInvoice,
    type InvoiceAllowance,
    type InvoiceInput,
    type InvoiceLineInput,
    type InvoiceProfile,
    type InvoiceTax,
} from '../../index.ts'
import { invoiceMistakes } from './invoice-mistakes.ts'

const party = {
    name: 'Example Business',
    address: { city: 'Berlin', postalCode: '10115', countryCode: 'DE' },
}
const standard = { category: 'S', rate: '19' } satisfies InvoiceTax
const reverseCharge = { category: 'AE', rate: '0' } satisfies InvoiceTax
const line = {
    name: 'Service',
    quantity: '1',
    unitCode: 'HUR',
    unitPrice: '100',
    tax: standard,
} satisfies InvoiceLineInput
const input = {
    number: 'INV-42',
    issueDate: '2026-12-01',
    dueDate: '2026-12-15',
    currency: 'EUR',
    seller: { ...party, vatId: 'DE123456789' },
    buyer: party,
    lines: [line],
} satisfies InvoiceInput

function taxed(tax: InvoiceTax, changes: Partial<InvoiceInput> = {}) {
    return {
        ...changes,
        lines: [{ ...line, tax }],
    }
}

/** The broken rules of an EN 16931 invoice, each with its place. */
function issues(changes: Partial<InvoiceInput>) {
    return validateInvoice(createInvoice({ ...input, ...changes }), {
        profile: 'EN 16931',
    }).map(({ rule, path }) => `${rule} ${path}`)
}

describe('validateInvoice', () => {
    test('a seller needs an identifier and a tax registration', () => {
        expect(issues({ seller: party })).toEqual([
            'BR-CO-26 seller.id',
            'BR-S-02 seller.vatId',
        ])
        const taxRegistrationId = '12/345/67890'
        expect(issues({ seller: { ...party, taxRegistrationId } })).toEqual([
            'BR-CO-26 seller.id',
        ])
        expect(
            issues({ seller: { ...party, id: 'S-1', taxRegistrationId } }),
        ).toEqual([])
    })

    test('an amount due needs a due date or payment terms', () => {
        const dueDate = undefined
        expect(issues({ dueDate })).toEqual(['BR-CO-25 dueDate'])
        expect(issues({ dueDate, paymentTerms: 'In 14 days' })).toEqual([])
        const free = [{ ...line, unitPrice: '0' }]
        expect(issues({ dueDate, lines: free })).toEqual([])
    })

    test('the rate has to fit the VAT category', () => {
        expect(issues(taxed({ category: 'S', rate: '0' }))).toEqual([
            'BR-S-05 lines[0].tax.rate',
        ])
        expect(issues(taxed({ category: 'Z', rate: '7' }))).toEqual([
            'BR-Z-05 lines[0].tax.rate',
        ])
    })

    test('an exemption needs a reason and other categories have none', () => {
        const exemptionReason = 'Education'
        expect(issues(taxed({ category: 'E', rate: '0' }))).toEqual([
            'BR-E-10 lines[0].tax.exemptionReason',
        ])
        expect(
            issues(taxed({ category: 'E', rate: '0', exemptionReason })),
        ).toEqual([])
        expect(issues(taxed({ ...standard, exemptionReason }))).toEqual([
            'BR-S-10 lines[0].tax.exemptionReason',
        ])
        const exemptionReasonCode = 'VATEX-EU-132'
        expect(issues(taxed({ ...standard, exemptionReasonCode }))).toEqual([
            'BR-S-10 lines[0].tax.exemptionReasonCode',
        ])
    })

    test('one reason explains everything with the same exemption', () => {
        const tax = { category: 'E', rate: '0' } satisfies InvoiceTax
        const lines = [
            { ...line, tax: undefined },
            { ...line, tax: { ...tax, exemptionReason: 'Education' } },
        ]
        expect(issues({ tax, lines })).toEqual([])
        expect(issues({ tax, lines: [lines[0]!, { ...line, tax }] })).toEqual([
            'BR-E-10 tax.exemptionReason',
            'BR-E-10 lines[1].tax.exemptionReason',
        ])
    })

    test('a reverse charge names the buyer and its reason code', () => {
        expect(issues(taxed(reverseCharge))).toEqual(['BR-AE-02 buyer.vatId'])
        const buyer = { ...party, vatId: 'ATU12345678' }
        expect(issues(taxed(reverseCharge, { buyer }))).toEqual([])
        expect(
            issues(
                taxed(
                    { ...reverseCharge, exemptionReasonCode: 'VATEX-EU-IC' },
                    { buyer },
                ),
            ),
        ).toEqual(['BR-AE-10 lines[0].tax.exemptionReasonCode'])
    })

    test('an allowance needs a fitting rate, but no reason', () => {
        const allowance = { amount: '0', tax: { ...standard, rate: '0' } }
        expect(
            issues({
                lines: [
                    line,
                    {
                        ...line,
                        tax: allowance.tax,
                        allowances: [{ amount: '1' }],
                    },
                ],
                allowances: [allowance, { amount: '5', tax: standard }],
            }),
        ).toEqual([
            'BR-S-05 lines[1].tax.rate',
            'BR-S-06 allowances[0].tax.rate',
        ])
    })

    test('a charge needs a reason and a fitting rate', () => {
        const amount = '1'
        const named = [
            { amount, reason: 'Shipping' },
            { amount, reasonCode: 'FC' },
        ]
        expect(
            issues({
                tax: standard,
                lines: [{ ...line, charges: [...named, { amount }] }],
                charges: [
                    { amount, tax: { ...standard, rate: '0' } },
                    ...named,
                ],
            }),
        ).toEqual([
            'BR-44 lines[0].charges[2].reason',
            'BR-38 charges[0].reason',
            'BR-S-07 charges[0].tax.rate',
        ])
        expect(
            issues({
                seller: { ...party, id: 'S-1' },
                charges: [{ amount, tax: standard, reason: 'Shipping' }],
            }),
        ).toEqual(['BR-S-02 seller.vatId', 'BR-S-04 seller.vatId'])
    })

    test('an unknown profile is an input error', () => {
        const profile = 'EXTENDED' as InvoiceProfile
        expect(
            validateInvoice(createInvoice(input), { profile }),
        ).toMatchObject([{ rule: 'INVOICE_INPUT', path: 'profile' }])
    })
})

describe('createInvoice', () => {
    const exempt = { category: 'E', rate: '0' } satisfies InvoiceTax
    function pair(first: InvoiceTax, second: InvoiceTax) {
        return [
            { ...line, tax: first },
            { ...line, tax: second },
        ]
    }
    const allowance = {
        amount: '1',
        tax: standard,
        reason: 'Discount',
    } satisfies InvoiceAllowance

    test.each<[path: string, changes: object]>([
        ['type', { type: 'receipt' }],
        ['currency', { currency: 'Euro' }],
        ['number', { number: ' ' }],
        ['number', { number: 'INV\u0000' }],
        ['dueDate', { dueDate: '15.12.2026' }],
        ['deliveryDate', { deliveryDate: '2026-13-01' }],
        ['seller', { seller: 'Example Business' }],
        ['seller.address', { seller: { ...party, address: null } }],
        ['buyer.name', { buyer: { ...party, name: '' } }],
        [
            'buyer.address.countryCode',
            {
                buyer: {
                    ...party,
                    address: { ...party.address, countryCode: 'Germany' },
                },
            },
        ],
        [
            'buyer.taxRegistrationId',
            { buyer: { ...party, taxRegistrationId: '1' } },
        ],
        [
            'buyer.contact.email',
            { buyer: { ...party, contact: { name: 'A', telephone: '1' } } },
        ],
        [
            'payment.meansCode',
            { payment: { meansCode: '10', iban: 'DE02120300000000202051' } },
        ],
        ['lines', { lines: 'Service' }],
        ['lines[0].quantity', { lines: [{ ...line, quantity: '0' }] }],
        ['lines[0].unitPrice', { lines: [{ ...line, unitPrice: '1,50' }] }],
        ['lines[0].unitCode', { lines: [{ ...line, unitCode: 'hour' }] }],
        ['lines[1].id', { lines: [{ ...line, id: '2' }, line] }],
        [
            'lines[0].tax.category',
            { lines: [{ ...line, tax: { category: 'X', rate: '0' } }] },
        ],
        [
            'lines[1].tax.exemptionReason',
            {
                lines: pair(
                    { ...exempt, exemptionReason: 'Education' },
                    { ...exempt, exemptionReason: 'Health care' },
                ),
            },
        ],
        [
            'lines[1].tax.exemptionReasonCode',
            {
                lines: pair(
                    { ...exempt, exemptionReasonCode: 'VATEX-EU-132' },
                    { ...exempt, exemptionReasonCode: 'VATEX-EU-143' },
                ),
            },
        ],
        [
            'allowances[0].amount',
            { allowances: [{ ...allowance, tax: { ...standard, rate: '7' } }] },
        ],
    ])('rejects a wrong %s', (path, changes) => {
        const error = invoiceMistakes({ ...input, ...changes })
        expect(error).toMatchObject({
            code: 'INVOICE_INVALID',
            path,
            details: { rule: 'INVOICE_INPUT' },
        })
        // Nothing else is wrong because of it.
        expect(error.issues).toMatchObject([{ rule: 'INVOICE_INPUT', path }])
    })

    test('one VAT breakdown combines the reason and the code of its lines', () => {
        const reason = { exemptionReason: 'Education' }
        const code = { exemptionReasonCode: 'VATEX-EU-132' }
        const { taxBreakdown } = createInvoice({
            ...input,
            lines: [
                ...pair({ ...exempt, ...reason }, exempt),
                { ...line, tax: { ...exempt, ...code } },
            ],
        })
        expect(taxBreakdown).toMatchObject([
            { tax: { ...exempt, ...reason, ...code }, taxableAmount: '300.00' },
        ])
    })

    test('payments keep a bank account without spaces', () => {
        const { payment } = createInvoice({
            ...input,
            payment: { iban: 'DE02 1203 0000 0000 2020 51' },
        })
        expect(payment).toMatchObject({
            meansCode: '58',
            iban: 'DE02120300000000202051',
        })
    })
})
