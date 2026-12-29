// `InvoicePaymentCode`: the content after EPC069-12, read back from a page,
// and the invoices that have no code.
import { describe, expect, test } from 'bun:test'
import { createElement as react } from 'react'
import {
    createInvoice,
    Document,
    type InvoiceInput,
    InvoicePaymentCode,
    type InvoicePaymentInput,
    Page,
    render,
    renderToIrSync,
} from '../../index.ts'
import { isCreditorReference } from '../../invoice/iban.ts'
import { paymentCode } from '../../invoice/payment-code.ts'
import * as React from '../../react.ts'
import { scanPage } from '../qr/scan.ts'
import { same } from '../same-bytes.ts'
import { input } from './generated-xml.tsx'

const payment: InvoicePaymentInput = { iban: 'DE02 1203 0000 0000 2020 51' }
const base: InvoiceInput = {
    ...input,
    seller: { ...input.seller, name: 'Beispiel Großhandel GmbH' },
    payment,
}

/** The lines of the code of an invoice with `changes`. */
function content(changes: Partial<InvoiceInput> = {}): string[] | undefined {
    const invoice = createInvoice({ ...base, ...changes })
    return paymentCode({ invoice, locale: 'de' })?.value.split('\n')
}

function document(changes: Partial<InvoiceInput> = {}) {
    const invoice = createInvoice({ ...base, ...changes })
    return (
        <Document lang="de" eInvoice={{ invoice, profile: 'EN 16931' }}>
            <Page size={{ width: 160, height: 160 }}>
                <InvoicePaymentCode className="w-[30mm]" />
            </Page>
        </Document>
    )
}

describe('InvoicePaymentCode', () => {
    test('fills in the transfer', () => {
        const { totals, number } = createInvoice(base)
        expect(content()).toEqual([
            'BCD',
            '002',
            '1',
            'SCT',
            '',
            'Beispiel Großhandel GmbH',
            'DE02120300000000202051',
            `EUR${totals.payableAmount}`,
            '',
            '',
            number,
        ])
    })

    test('takes the account holder, the BIC and the reference', () => {
        const lines = content({
            payment: {
                ...payment,
                accountName: 'Beispiel\nVerwaltung  GmbH',
                bic: 'bylademm xxx',
                reference: 'Rechnung 42, Kunde 7',
            },
        })
        expect(lines?.[4]).toBe('BYLADEMMXXX')
        expect(lines?.[5]).toBe('Beispiel Verwaltung GmbH')
        expect(lines?.slice(8)).toEqual(['', '', 'Rechnung 42, Kunde 7'])
    })

    test('a creditor reference is a structured one', () => {
        expect(
            content({
                payment: { ...payment, reference: 'RF18 5390 0754 7034' },
            })?.slice(8),
        ).toEqual(['', 'RF18539007547034'])
        // With a typing error, it is a text that the seller still reads.
        expect(
            content({
                payment: { ...payment, reference: 'RF19 5390 0754 7034' },
            })?.slice(8),
        ).toEqual(['', '', 'RF19 5390 0754 7034'])
        expect(isCreditorReference('RF18')).toBe(false)
    })

    test('keeps to the lengths of the guideline', () => {
        const lines = content({
            payment: {
                ...payment,
                accountName: 'Ä'.repeat(100),
                reference: '€'.repeat(200),
            },
        })
        expect(lines?.[5]).toBe('Ä'.repeat(70))
        const bytes = new TextEncoder().encode(lines?.join('\n')).length
        expect(bytes).toBeLessThanOrEqual(331)
        expect(bytes).toBeGreaterThan(331 - 3)
        expect(
            content({
                payment: { ...payment, reference: 'a'.repeat(200) },
            })?.[10],
        ).toBe('a'.repeat(140))
    })

    test('keeps room for the reference after a long name', () => {
        for (const reference of ['RE-1', 'RF18539007547034']) {
            const lines = content({
                payment: {
                    ...payment,
                    bic: 'BYLADEM1001',
                    accountName: '😀'.repeat(70),
                    reference,
                },
            })
            expect(lines?.[5]).toBe('😀'.repeat(35))
            expect(lines?.at(-1)).toBe(reference)
            const { length } = new TextEncoder().encode(lines?.join('\n'))
            expect(length).toBeLessThanOrEqual(331)
        }
    })

    test('an account outside of the EEA needs its BIC', () => {
        const swiss = { iban: 'CH93 0076 2011 6238 5295 7' }
        expect(content({ payment: swiss })).toBeUndefined()
        expect(
            content({ payment: { ...swiss, bic: 'POFICHBEXXX' } })?.slice(4, 7),
        ).toEqual([
            'POFICHBEXXX',
            'Beispiel Großhandel GmbH',
            'CH9300762011623852957',
        ])
    })

    test('an invoice that nobody pays by SEPA transfer has none', () => {
        const directDebit: InvoicePaymentInput = {
            meansCode: '59',
            mandateReference: 'M-1042',
            creditorId: 'DE98 ZZZ 09999999999',
        }
        const { taxInclusive } = createInvoice(base).totals
        for (const changes of [
            { payment: undefined },
            { payment: directDebit },
            { type: 'credit-note' },
            { currency: 'CHF' },
            { prepaidAmount: taxInclusive },
        ] satisfies Partial<InvoiceInput>[]) {
            expect(content(changes)).toBeUndefined()
        }
        const [page] = renderToIrSync(document({ type: 'credit-note' })).pages
        expect(page).not.toHaveProperty('children')
    })

    test('is read back from the page and the same in React', async () => {
        const invoice = createInvoice(base)
        const [own, inReact] = await Promise.all([
            render(document()),
            React.renderToPdf(
                react(
                    React.Document,
                    {
                        lang: 'de',
                        eInvoice: { invoice, profile: 'EN 16931' },
                    },
                    react(
                        React.Page,
                        { size: { width: 160, height: 160 } },
                        react(React.InvoicePaymentCode, {
                            className: 'w-[30mm]',
                        }),
                    ),
                ),
            ),
        ])
        expect(same(own, inReact)).toBe(true)
        expect(await scanPage(own)).toBe(content()?.join('\n'))
        const [node] = renderToIrSync(document()).pages[0]?.children ?? []
        expect(node).toMatchObject({
            alt: 'QR-Code, der die Überweisung in der Banking-App ausfüllt',
        })
    })
})
