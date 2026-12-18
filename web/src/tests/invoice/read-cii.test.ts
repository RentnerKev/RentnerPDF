import { describe, expect, test } from 'bun:test'
import { invoiceToXml } from '../../index.ts'
import { readCii } from '../../invoice/read-cii.ts'
import type { InvoiceSummary } from '../../invoice/Types/summary.ts'
import { fixture } from '../fixtures.ts'
import { eInvoiceSamples } from '../standards/e-invoices.tsx'
import { withDomParser } from './dom-parser.ts'

const read = (xml: string | Uint8Array) =>
    withDomParser(() =>
        readCii(typeof xml === 'string' ? new TextEncoder().encode(xml) : xml),
    )

async function summaryOf(xml: string | Uint8Array): Promise<InvoiceSummary> {
    const reading = await read(xml)
    if (reading.status !== 'ready') throw new Error(reading.status)
    return reading.summary
}

const cii = (profile: string, body: string, encoding = 'UTF-8') =>
    `<?xml version="1.0" encoding="${encoding}"?>
<CrossIndustryInvoice xmlns="urn:un:unece:uncefact:data:standard:CrossIndustryInvoice:100" xmlns:a="urn:un:unece:uncefact:data:standard:ReusableAggregateBusinessInformationEntity:100">
    <ExchangedDocumentContext><a:GuidelineSpecifiedDocumentContextParameter><a:ID>${profile}</a:ID></a:GuidelineSpecifiedDocumentContextParameter></ExchangedDocumentContext>
    ${body}
</CrossIndustryInvoice>`

describe('the summary of an invoice', () => {
    test('has the values of the Factur-X fixture', async () => {
        expect(await summaryOf(fixture('zugferd/factur-x.xml'))).toEqual({
            profile: 'EN 16931',
            number: 'RE-2026-0042',
            typeCode: '380',
            issueDate: '2026-12-01',
            currency: 'EUR',
            seller: {
                name: 'Muster IT GmbH',
                vatId: 'DE123456789',
                taxRegistrationId: undefined,
                address: {
                    line1: 'Musterstraße 1',
                    line2: undefined,
                    postalCode: '12345',
                    city: 'Musterstadt',
                    countryCode: 'DE',
                },
            },
            buyer: {
                name: 'Beispiel AG',
                vatId: undefined,
                taxRegistrationId: undefined,
                address: {
                    line1: 'Beispielweg 2',
                    line2: undefined,
                    postalCode: '54321',
                    city: 'Beispielstadt',
                    countryCode: 'DE',
                },
            },
            totals: {
                taxExclusive: '705.00',
                taxTotal: '133.95',
                taxInclusive: '838.95',
                prepaid: undefined,
                payableAmount: '838.95',
            },
        })
    })

    test('has what the invoices of the package contain', async () => {
        const formats = [
            ['factur-x', 'EN 16931'],
            ['xrechnung-cii', 'XRECHNUNG'],
        ] as const
        const cases = eInvoiceSamples().flatMap(({ invoice }) =>
            formats.map(([format, profile]) => ({
                invoice,
                profile,
                xml: invoiceToXml(invoice, { format }),
            })),
        )
        for (const { invoice, profile, xml } of cases) {
            // oxlint-disable-next-line no-await-in-loop -- The parser is a global.
            const summary = await summaryOf(xml)
            const { totals, seller, buyer } = invoice
            expect(summary).toMatchObject({
                profile,
                number: invoice.number,
                typeCode: invoice.type === 'credit-note' ? '381' : '380',
                issueDate: invoice.issueDate,
                currency: invoice.currency,
                seller: { name: seller.name, address: seller.address },
                buyer: { name: buyer.name, address: buyer.address },
                totals: {
                    taxExclusive: totals.taxExclusive,
                    taxTotal: totals.taxTotal,
                    taxInclusive: totals.taxInclusive,
                    payableAmount: totals.payableAmount,
                },
            })
            expect(summary.seller.vatId).toBe(seller.vatId)
            expect(summary.seller.taxRegistrationId).toBe(
                seller.taxRegistrationId,
            )
        }
    })

    test('names the profile by its identifier', async () => {
        for (const [identifier, profile] of [
            ['urn:factur-x.eu:1p0:minimum', 'MINIMUM'],
            ['urn:zugferd.de:2p0:minimum', 'MINIMUM'],
            ['urn:factur-x.eu:1p0:basicwl', 'BASIC WL'],
            [
                'urn:cen.eu:en16931:2017#compliant#urn:factur-x.eu:1p0:basic',
                'BASIC',
            ],
            ['urn:cen.eu:en16931:2017', 'EN 16931'],
            [
                'urn:cen.eu:en16931:2017#conformant#urn:factur-x.eu:1p0:extended',
                'EXTENDED',
            ],
            [
                'urn:cen.eu:en16931:2017#compliant#urn:xoev-de:kosit:standard:xrechnung_2.3',
                'XRECHNUNG',
            ],
            ['urn:example:profile', 'urn:example:profile'],
        ] as const)
            // oxlint-disable-next-line no-await-in-loop -- The parser is a global.
            expect((await summaryOf(cii(identifier, ''))).profile).toBe(profile)
    })

    test('takes the VAT in the currency of the invoice and leaves out what is absent', async () => {
        const summary = await summaryOf(
            cii(
                'urn:factur-x.eu:1p0:minimum',
                `<SupplyChainTradeTransaction><a:ApplicableHeaderTradeSettlement>
                    <a:InvoiceCurrencyCode> CHF </a:InvoiceCurrencyCode>
                    <a:SpecifiedTradeSettlementHeaderMonetarySummation>
                        <a:TaxTotalAmount currencyID="EUR">8.50</a:TaxTotalAmount>
                        <a:TaxTotalAmount currencyID="CHF">8.10</a:TaxTotalAmount>
                        <a:TotalPrepaidAmount>50.00</a:TotalPrepaidAmount>
                        <a:DuePayableAmount/>
                    </a:SpecifiedTradeSettlementHeaderMonetarySummation>
                </a:ApplicableHeaderTradeSettlement></SupplyChainTradeTransaction>`,
            ),
        )
        expect(summary.currency).toBe('CHF')
        expect(summary.number).toBeUndefined()
        expect(summary.seller.name).toBeUndefined()
        expect(summary.totals).toEqual({
            taxExclusive: undefined,
            taxTotal: '8.10',
            taxInclusive: undefined,
            prepaid: '50.00',
            payableAmount: undefined,
        })
    })

    test('reads other encodings than UTF-8', async () => {
        const body =
            '<ExchangedDocument><a:ID>Käufer 1</a:ID></ExchangedDocument>'
        const latin = cii('x', body, 'ISO-8859-1')
        const utf16 = `\uFEFF${cii('x', body, 'UTF-16')}`
        for (const bytes of [
            Buffer.from(latin, 'latin1'),
            Buffer.from(utf16, 'utf16le'),
            Buffer.from(utf16, 'utf16le').swap16(),
            Buffer.from(`\uFEFF${cii('x', body)}`),
        ])
            // oxlint-disable-next-line no-await-in-loop -- The parser is a global.
            expect((await summaryOf(bytes)).number).toBe('Käufer 1')
    })
})

test('XML of another kind is unsupported', async () => {
    for (const xml of [
        '<rsm:CrossIndustryDocument xmlns:rsm="urn:ferd:CrossIndustryDocument:invoice:1p0"/>',
        '<rsm:SCRDMCCBDACIOMessageStructure xmlns:rsm="urn:un:unece:uncefact:data:SCRDMCCBDACIOMessageStructure:100"/>',
        '<Invoice xmlns="urn:oasis:names:specification:ubl:schema:xsd:Invoice-2"/>',
        '<CrossIndustryInvoice/>',
    ])
        // oxlint-disable-next-line no-await-in-loop -- The parser is a global.
        expect(await read(xml)).toEqual({ status: 'unsupported' })
})

test('damaged XML is unreadable', async () => {
    const unreadable = { status: 'unreadable' } as const
    for (const xml of [
        '',
        'no markup',
        '<CrossIndustryInvoice>',
        '<!DOCTYPE a [<!ENTITY b "c">]><a>&b;</a>',
        cii('x', '', 'unknown'),
        Buffer.from(cii('ä', ''), 'latin1'),
    ])
        // oxlint-disable-next-line no-await-in-loop -- The parser is a global.
        expect(await read(xml)).toEqual(unreadable)
    // A runtime without DOMParser cannot read any.
    expect(readCii(fixture('zugferd/factur-x.xml'))).toEqual(unreadable)
})
