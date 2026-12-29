// The order, the delivery and the item of an invoice: what createInvoice()
// takes, refuses and writes.
import { describe, expect, test } from 'bun:test'
import {
    createInvoice,
    type InvoiceInput,
    type InvoiceXmlFormat,
    invoiceToXml,
    readXmlInvoice,
    validateXmlInvoice,
} from '../../index.ts'
import { eInvoiceSamples } from '../standards/e-invoices.tsx'
import { input, line } from './generated-xml.tsx'
import { invoiceMistakes } from './invoice-mistakes.ts'

const formats: readonly InvoiceXmlFormat[] = [
    'factur-x',
    'xrechnung-cii',
    'xrechnung-ubl',
]
const { address } = input.buyer

/** The data that readXmlInvoice() finds in the XML of `source`. */
async function written(source: InvoiceInput, format: InvoiceXmlFormat) {
    const xml = invoiceToXml(createInvoice(source), { format })
    expect(await validateXmlInvoice(xml)).toMatchObject({
        status: 'valid',
        findings: [],
    })
    const reading = await readXmlInvoice(xml)
    if (reading.status !== 'ready') throw new Error(reading.status)
    return reading.invoice
}

/** The paths and rules of the mistakes in a changed input. */
function mistakes(changes: object): string[] {
    return invoiceMistakes({ ...input, ...changes }).issues.map(
        ({ rule, path }) => `${rule} ${path}`,
    )
}

/** The mistakes in the changed line of an invoice. */
function lineMistakes(changes: object): string[] {
    return mistakes({ lines: [{ ...line, ...changes }] })
}

describe('order details', () => {
    const [sample, creditNote] = ['order-details', 'order-details-credit-note']
        .map((name) => eInvoiceSamples().find((entry) => entry.name === name))
        .map((entry) => {
            if (entry === undefined) throw new Error('Expected a sample')
            return entry.invoice
        })
    if (sample === undefined || creditNote === undefined)
        throw new Error('Expected both samples')

    test.each(formats)('come back from the XML of %s', async (format) => {
        const invoice = await written(sample, format)
        expect(invoice).toMatchObject({
            purchaseOrderReference: { value: 'PO-2026-118' },
            salesOrderReference: { value: 'SO-2026-55' },
            contractReference: { value: 'CONTRACT-2026-3' },
            projectReference: { value: 'PROJ-2026-7' },
            despatchAdviceReference: { value: 'DN-2026-204' },
            invoicingPeriod: {
                start: { value: '2026-11-01' },
                end: { value: '2026-11-30' },
            },
            delivery: {
                partyName: { value: 'Example Warehouse' },
                date: { value: '2026-11-30' },
                address: {
                    line1: { value: 'Example Dock 3' },
                    line2: { value: 'Gate B' },
                    city: { value: 'Bremen' },
                    postalCode: { value: '28195' },
                    countryCode: { value: 'DE' },
                },
            },
            lines: [
                {
                    item: {
                        name: { value: 'Consulting' },
                        description: {
                            value: 'Review of the network & its documentation',
                        },
                    },
                    period: {
                        start: { value: '2026-11-16' },
                        end: { value: '2026-11-20' },
                    },
                },
                {
                    item: {
                        sellerId: { value: 'ART-1001' },
                        buyerId: { value: 'B-77' },
                        standardId: {
                            value: '04012345123456',
                            scheme: { value: '0160' },
                        },
                    },
                    period: { start: { value: '2026-11-23' } },
                },
            ],
        })
        expect(invoice.lines[1]?.period?.end).toBeUndefined()
    })

    test.each(formats)(
        'have a place in a credit note in %s',
        async (format) => {
            const invoice = await written(creditNote, format)
            expect(invoice).toMatchObject({
                projectReference: { value: 'PROJ-2026-7' },
                salesOrderReference: { value: 'SO-2026-55' },
                invoicingPeriod: { end: { value: '2026-11-30' } },
                delivery: { address: { city: { value: 'Bremen' } } },
            })
            // UBL cannot leave out the number of the purchase order.
            expect(invoice.purchaseOrderReference?.value).toBe(
                format === 'xrechnung-ubl' ? 'NA' : undefined,
            )
        },
    )

    test('leave the XML of an invoice without them as it was', () => {
        const invoice = createInvoice(input)
        for (const format of formats) {
            const xml = invoiceToXml(invoice, { format })
            for (const name of [
                'Period',
                'Reference>',
                'ReferencedDocument',
                'Project',
                'ShipTo',
                'cac:Delivery',
                'Description',
                'AssignedID',
                'Identification>',
            ])
                expect(xml.replaceAll('BuyerReference>', '')).not.toContain(
                    name,
                )
        }
    })

    test('stay on an invoice that is made from another one', () => {
        const copy: unknown = JSON.parse(JSON.stringify(sample))
        expect(createInvoice(copy as InvoiceInput)).toEqual(sample)
    })
})

describe('the mistakes', () => {
    test('of a period name the rule', () => {
        const periods = [
            {},
            { start: '2026-12-02', end: '2026-12-01' },
            { start: '01.12.2026', end: '2026-12-01' },
            { from: '2026-12-01' },
        ]
        expect(
            periods.map((invoicingPeriod) => mistakes({ invoicingPeriod })),
        ).toEqual([
            ['BR-CO-19 invoicingPeriod'],
            ['BR-29 invoicingPeriod.end'],
            ['INVOICE_INPUT invoicingPeriod.start'],
            ['INVOICE_INPUT invoicingPeriod.from', 'BR-CO-19 invoicingPeriod'],
        ])
        expect(periods.map((period) => lineMistakes({ period }))).toEqual([
            ['BR-CO-20 lines[0].period'],
            ['BR-30 lines[0].period.end'],
            ['INVOICE_INPUT lines[0].period.start'],
            ['INVOICE_INPUT lines[0].period.from', 'BR-CO-20 lines[0].period'],
        ])
        const day = { start: '2026-12-01', end: '2026-12-01' }
        expect(
            createInvoice({ ...input, invoicingPeriod: day }).invoicingPeriod,
        ).toEqual(day)
    })

    test('come together, each with its path', () => {
        expect(
            mistakes({
                purchaseOrderReference: 118,
                contractReference: ' ',
                delivery: { address: { ...address, countryCode: 'Germany' } },
                lines: [
                    {
                        ...line,
                        description: '',
                        sellerItemId: 7,
                        standardId: { id: '04012345123456', scheme: 'GTIN' },
                    },
                ],
            }).toSorted(),
        ).toEqual(
            [
                'purchaseOrderReference',
                'contractReference',
                'delivery.address.countryCode',
                'lines[0].description',
                'lines[0].sellerItemId',
                'lines[0].standardId.scheme',
            ]
                .map((path) => `INVOICE_INPUT ${path}`)
                .toSorted(),
        )
    })

    test('of a delivery and an item number say what is missing', () => {
        expect(mistakes({ delivery: { partyName: 'Warehouse' } })).toEqual([
            'INVOICE_INPUT delivery.address',
        ])
        expect(mistakes({ delivery: address })).toContain(
            'INVOICE_INPUT delivery.city',
        )
        expect(lineMistakes({ standardId: '04012345123456' })).toEqual([
            'INVOICE_INPUT lines[0].standardId',
        ])
        expect(
            invoiceMistakes({
                ...input,
                lines: [{ ...line, standardId: { id: '04012345123456' } }],
            }).message,
        ).toBe(
            'Expected an identifier scheme of ISO 6523 with four digits, such as "0160" for a GTIN, but it is missing (at lines[0].standardId.scheme)',
        )
    })
})
