import { describe, expect, test } from 'bun:test'
import { createElement as react } from 'react'
import {
    createInvoice,
    Document,
    type DocumentProps,
    InvoiceAmount,
    InvoiceDate,
    type InvoiceInput,
    InvoiceLines,
    InvoiceNotes,
    InvoiceParty,
    InvoicePaymentTerms,
    InvoiceTotals,
    invoiceToXml,
    Page,
    renderToIrSync,
} from '../../index.ts'
import { encodeDocument } from '../../engine/encode.ts'
import { partyLines } from '../../invoice/presentation.ts'
import type { Document as WireDocument } from '../../ir/ir.generated.ts'
import type { PdfNode } from '../../jsx/Types/element.types.ts'
import * as React from '../../react.ts'
import { renderToMarkup } from '../../react/render.ts'
import { sameDocument } from '../../react/same-document.ts'

const input: InvoiceInput = {
    number: 'INV-2026-42',
    issueDate: '2026-12-01',
    deliveryDate: '2026-11-30',
    dueDate: '2026-12-19',
    currency: 'EUR',
    buyerReference: 'BUYER-42',
    seller: {
        name: 'Example Seller',
        address: {
            line1: 'Example Street 1',
            city: 'Berlin',
            postalCode: '10115',
            countryCode: 'DE',
        },
        vatId: 'DE123456789',
        electronicAddress: { id: 'seller@example.com', scheme: 'EM' },
        contact: {
            name: 'Accounts Receivable',
            telephone: '+49 30 12345678',
            email: 'accounts@example.com',
        },
    },
    buyer: {
        name: 'Example Buyer',
        address: {
            line1: 'Example Street 2',
            city: 'Hamburg',
            postalCode: '20095',
            countryCode: 'DE',
        },
        vatId: 'DE987654321',
        electronicAddress: { id: 'buyer@example.com', scheme: 'EM' },
    },
    lines: [
        {
            name: 'Training',
            quantity: '1',
            unitCode: 'C62',
            unitPrice: '9007199254740993.01',
            tax: {
                category: 'E',
                rate: '0',
                exemptionReason: 'Exempt training',
            },
        },
        {
            name: 'Consulting',
            quantity: '0.025',
            unitCode: 'HUR',
            unitPrice: '1.234567890123',
            tax: { category: 'AE', rate: '0' },
        },
    ],
    payment: { iban: 'DE02120300000000202051', reference: 'PAY-42' },
    paymentTerms: 'Pay by the due date.',
    notes: ['Thank you.'],
}

const lang = 'de-DE'
const creationDate = '2026-12-01'
const utf8 = new TextDecoder()

/** A new element, and a new invoice, as on every render of a component. */
function invoiceDocument(number: string) {
    return (
        <Document
            eInvoice={{
                invoice: createInvoice({ ...input, number }),
                profile: 'EN 16931',
            }}
        >
            <Page>
                <InvoiceAmount />
            </Page>
        </Document>
    )
}

function Fail(): never {
    throw new Error('Unexpected evaluation')
}

describe('electronic invoice components', () => {
    test('memoizes the CII attachments independently for each profile', () => {
        const invoice = createInvoice(input)
        const facturX = invoiceToXml(invoice, { format: 'factur-x' })
        const xRechnung = invoiceToXml(invoice, { format: 'xrechnung-cii' })
        expect(xRechnung).not.toBe(facturX)
        for (const [profile, expected] of [
            ['EN 16931', facturX],
            ['XRECHNUNG', xRechnung],
        ] as const) {
            function render() {
                return renderToIrSync(
                    <Document eInvoice={{ invoice, profile }}>
                        <Page />
                    </Document>,
                )
            }
            const first = render()
            const second = render()
            expect(first.attachments?.[0]?.src).toBe(expected)
            expect(second.attachments?.[0]?.src).toBe(expected)
            expect(first.attachments?.[0]).not.toBe(second.attachments?.[0])
        }
    })

    test('equal invoice documents are the same document for usePdf', () => {
        expect(
            sameDocument(
                invoiceDocument('INV-2026-42'),
                invoiceDocument('INV-2026-42'),
            ),
        ).toBe(true)
        expect(
            sameDocument(
                invoiceDocument('INV-2026-42'),
                invoiceDocument('INV-2026-43'),
            ),
        ).toBe(false)
    })

    test('own JSX and React use the same exact XML, text columns and localized values', async () => {
        const invoice = createInvoice(input)
        const eInvoice = { invoice, profile: 'EN 16931' } as const
        const own = renderToIrSync(
            <Document
                lang={lang}
                creationDate={creationDate}
                eInvoice={eInvoice}
            >
                <Page>
                    <InvoiceParty party="buyer" className="mb-4" />
                    <InvoiceLines className="mt-4" />
                    <InvoiceTotals className="ml-auto" />
                    <InvoicePaymentTerms />
                    <InvoiceNotes />
                    <InvoiceAmount className="font-bold" />
                    <InvoiceDate />
                    <InvoiceDate field="deliveryDate" />
                    <InvoiceDate field="dueDate" />
                </Page>
            </Document>,
        )
        const viaReact = await renderToMarkup(
            react(
                React.Document,
                { lang, creationDate, eInvoice },
                react(
                    React.Page,
                    {},
                    react(React.InvoiceParty, {
                        party: 'buyer',
                        className: 'mb-4',
                    }),
                    react(React.InvoiceLines, { className: 'mt-4' }),
                    react(React.InvoiceTotals, { className: 'ml-auto' }),
                    react(React.InvoicePaymentTerms),
                    react(React.InvoiceNotes),
                    react(React.InvoiceAmount, { className: 'font-bold' }),
                    react(React.InvoiceDate),
                    react(React.InvoiceDate, { field: 'deliveryDate' }),
                    react(React.InvoiceDate, { field: 'dueDate' }),
                ),
            ),
        )
        expect(own.standards).toEqual(['pdf-a-3b'])
        expect(own.facturX).toEqual({
            conformanceLevel: 'EN 16931',
            documentFileName: 'factur-x.xml',
        })
        const xml = invoiceToXml(invoice, { format: 'factur-x' })
        expect(own.attachments).toEqual([
            {
                name: 'factur-x.xml',
                src: xml,
                mimeType: 'text/xml',
                description: 'Factur-X invoice',
                relationship: 'Alternative',
            },
        ])
        expect(utf8.decode(viaReact.assets[0])).toBe(xml)
        expect(xml).toContain(
            `<ram:DuePayableAmount>${invoice.totals.payableAmount}</ram:DuePayableAmount>`,
        )

        const encoded = encodeDocument(own)
        const ir = JSON.parse(utf8.decode(encoded.ir)) as WireDocument
        const ownChannel = ir.channel
        const reactChannel = viaReact.channel
        expect(encoded.assets[ownChannel?.values ?? -1]).toHaveLength(0)
        expect(viaReact.assets[reactChannel?.values ?? -1]).toHaveLength(0)
        const ownCells = utf8.decode(encoded.assets[ownChannel?.text ?? -1])
        expect(utf8.decode(viaReact.assets[reactChannel?.text ?? -1])).toBe(
            ownCells,
        )
        expect(viaReact.assets[reactChannel?.ends ?? -1]).toEqual(
            encoded.assets[ownChannel?.ends ?? -1],
        )
        expect(ownCells).toContain('9.007.199.254.740.993,01\u00a0€')
        expect(ownCells).toContain('9.007.199.254.740.993,04\u00a0€')
        expect(ownCells).toContain('1,234567890123\u00a0€')
        expect(ownCells).toContain('0,025 HUR')
        const [lines, totals] =
            own.pages[0]?.children?.filter((node) => node.t === 'table') ?? []
        expect(lines?.data).toMatchObject([
            { tax: 'Steuerbefreit' },
            { tax: 'Steuerschuldumkehr' },
        ])
        expect(totals?.data).toContainEqual({
            label: 'Steuerbefreit',
            amount: '0,00\u00a0€',
        })
        expect(totals?.data).toContainEqual({
            label: 'Steuerschuldumkehr',
            amount: '0,00\u00a0€',
        })
        const markup = utf8.decode(viaReact.markup)
        expect(markup).toContain('standards="[&quot;pdf-a-3b&quot;]"')
        expect(markup).toContain('factur-x.xml')
        expect(markup).toContain('Alternative')
        expect(markup).toContain('class="mt-4"')
        expect(markup).toContain('class="ml-auto"')
        for (const visible of [
            'Käufer',
            'Example Buyer',
            'Käuferreferenz: BUYER-42',
            'IBAN: DE02120300000000202051',
            'Verwendungszweck: PAY-42',
            'Fällig am: 19.12.2026',
            'Thank you.',
            'Umsatzsteuerbefreiung: Exempt training',
            'Steuerschuldnerschaft des Leistungsempfängers',
            '9.007.199.254.740.993,04\u00a0€',
            '01.12.2026',
            '30.11.2026',
            '19.12.2026',
        ]) {
            expect(markup).toContain(`>${visible}</rpdf-text>`)
            expect(utf8.decode(encoded.ir)).toContain(JSON.stringify(visible))
        }
    })

    test.each([
        ['de-DE', '7,123456789012\u00a0%', 'USt.', 'Nullsteuersatz'],
        ['en-US', '7.123456789012%', 'VAT', 'Zero-rated'],
    ])(
        'shows exact VAT rates and labels zero-rated items in %s',
        (locale, rate, vat, zeroRated) => {
            const invoice = createInvoice({
                ...input,
                lines: [
                    {
                        name: 'Printing',
                        quantity: '1',
                        unitCode: 'C62',
                        unitPrice: '10.00',
                        tax: { category: 'S', rate: '7.123456789012' },
                    },
                    {
                        name: 'Manual',
                        quantity: '1',
                        unitCode: 'C62',
                        unitPrice: '5.00',
                        tax: { category: 'Z', rate: '0' },
                    },
                ],
            })
            const own = renderToIrSync(
                <Document
                    lang={locale}
                    eInvoice={{ invoice, profile: 'EN 16931' }}
                >
                    <Page>
                        <InvoiceLines />
                        <InvoiceTotals />
                    </Page>
                </Document>,
            )
            const [lines, totals] =
                own.pages[0]?.children?.filter((node) => node.t === 'table') ??
                []
            expect(lines?.data).toMatchObject([
                { tax: rate },
                { tax: zeroRated },
            ])
            expect(
                totals?.data?.map((row: object) => Reflect.get(row, 'label')),
            ).toEqual(expect.arrayContaining([`${vat} ${rate}`, zeroRated]))
        },
    )

    test('keeps PDF/A-3u, composes other attachments, and embeds XRechnung CII', async () => {
        const invoice = createInvoice(input)
        const attributes = {
            standard: 'pdf-a-3u',
            eInvoice: { invoice, profile: 'XRECHNUNG' },
            attachments: [
                {
                    name: 'terms.txt',
                    src: 'terms',
                    mimeType: 'text/plain',
                    description: 'Terms',
                },
            ],
        } as const
        const own = renderToIrSync(
            <Document {...attributes}>
                <Page>
                    <InvoiceAmount field="taxExclusive" />
                </Page>
            </Document>,
        )
        const viaReact = await renderToMarkup(
            react(
                React.Document,
                attributes,
                react(
                    React.Page,
                    {},
                    react(React.InvoiceAmount, { field: 'taxExclusive' }),
                ),
            ),
        )
        const xml = invoiceToXml(invoice, { format: 'xrechnung-cii' })
        expect(own.standards).toEqual(['pdf-a-3u'])
        expect(own.facturX).toEqual({
            conformanceLevel: 'XRECHNUNG',
            documentFileName: 'xrechnung.xml',
        })
        expect(own.attachments?.map(({ name, src }) => [name, src])).toEqual([
            ['terms.txt', 'terms'],
            ['xrechnung.xml', xml],
        ])
        expect(viaReact.assets.map((asset) => utf8.decode(asset))).toEqual([
            'terms',
            xml,
        ])
        const markup = utf8.decode(viaReact.markup)
        expect(markup).toContain('standards="[&quot;pdf-a-3u&quot;]"')
        expect(markup).toContain('xrechnung.xml')
        expect(markup).toContain('>€9,007,199,254,740,993.04</rpdf-text>')
    })

    test.each([
        ['standard', { standard: 'pdf-a-3a' }],
        ['standard', { standard: ['pdf-a-3b', 'pdf-ua-1'] }],
        ['facturX', { facturX: { conformanceLevel: 'EN 16931' } }],
        [
            'attachments[0].name',
            { attachments: [{ name: 'factur-x.xml', src: '' }] },
        ],
        [
            'attachments[0].name',
            { attachments: [{ name: 'XRechnung.xml', src: '' }] },
        ],
    ] as const satisfies readonly (readonly [
        string,
        DocumentProps<PdfNode>,
    ])[])(
        'rejects conflicting %s before it renders children',
        async (path, conflict) => {
            const eInvoice = {
                invoice: createInvoice(input),
                profile: 'EN 16931',
            } as const
            const expected = { code: 'INVOICE_INVALID', path }
            expect(() =>
                renderToIrSync(
                    <Document {...conflict} eInvoice={eInvoice}>
                        <Fail />
                    </Document>,
                ),
            ).toThrow(expect.objectContaining(expected))
            await expect(
                renderToMarkup(
                    react(
                        React.Document,
                        { ...conflict, eInvoice },
                        react(Fail),
                    ),
                ),
            ).rejects.toMatchObject(expected)
        },
    )

    test('explains when a component has no invoice context', async () => {
        const expected = { code: 'INVOICE_INVALID', path: 'eInvoice' }
        expect(() =>
            renderToIrSync(
                <Document>
                    <Page>
                        <InvoiceAmount />
                    </Page>
                </Document>,
            ),
        ).toThrow(expect.objectContaining(expected))
        await expect(
            renderToMarkup(
                react(
                    React.Document,
                    {},
                    react(React.Page, {}, react(React.InvoiceAmount)),
                ),
            ),
        ).rejects.toMatchObject(expected)
    })
})

/** The buyer's postal code and city line for an address and locale. */
function cityLine(
    locale: string,
    address: { city: string; postalCode: string; countryCode: string },
) {
    const invoice = createInvoice({
        ...input,
        buyer: { ...input.buyer, address },
    })
    return partyLines({ invoice, locale }, { party: 'buyer' }).find((line) =>
        line.includes(address.city),
    )
}

describe('invoice party address', () => {
    test('orders postal code and city by the address country', () => {
        const vienna = { city: 'Vienna', postalCode: '1010', countryCode: 'AT' }
        const paris = { city: 'Paris', postalCode: '75001', countryCode: 'FR' }
        const london = {
            city: 'London',
            postalCode: 'SW1A 1AA',
            countryCode: 'GB',
        }
        expect(cityLine('en', vienna)).toBe('1010 Vienna')
        expect(
            cityLine('en', {
                city: 'Bucharest',
                postalCode: '010011',
                countryCode: 'RO',
            }),
        ).toBe('010011 Bucharest')
        expect(cityLine('fr', paris)).toBe('75001 Paris')
        expect(cityLine('de-DE', vienna)).toBe('1010 Vienna')
        expect(cityLine('de-DE', london)).toBe('London SW1A 1AA')
        expect(cityLine('en-GB', london)).toBe('London SW1A 1AA')
    })

    test('keeps the order of the document language for other countries', () => {
        const tokyo = {
            city: 'Tokyo',
            postalCode: '100-0001',
            countryCode: 'JP',
        }
        expect(cityLine('de', tokyo)).toBe('100-0001 Tokyo')
        expect(cityLine('en', tokyo)).toBe('Tokyo 100-0001')
    })
})
