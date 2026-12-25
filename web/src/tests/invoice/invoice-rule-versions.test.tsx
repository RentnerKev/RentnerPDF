// The rules of EN 16931 depend on the profile: XRechnung keeps the release
// 1.3.16 of the CEN validation artefacts, the other profiles use 1.3.17. The
// invoices that RentnerPDF writes and those it receives, with the codes that
// came and went between the releases and the elements of newer CII versions.
import { describe, expect, test } from 'bun:test'
import {
    caseSnapshots,
    type InvoiceCase,
} from '../../../../scripts/standards/invoice-corpus.ts'
import {
    createInvoice,
    createXmlInvoiceReport,
    Document,
    type InvoiceInput,
    type InvoiceProfile,
    invoiceToXml,
    Page,
    readXmlInvoice,
    renderToIr,
    RentnerPdfError,
    Text,
    validateXmlInvoice,
    type XmlInvoiceValidationReport,
} from '../../index.ts'
import { eInvoiceSamples } from '../standards/e-invoices.tsx'

const [sample] = eInvoiceSamples() as [
    ReturnType<typeof eInvoiceSamples>[number],
]

/** An invoice with codes that the release 1.3.17 added. */
const addedCodes = createInvoice({
    number: 'INV-2026-419',
    issueDate: '2026-12-01',
    deliveryDate: '2026-11-30',
    dueDate: '2026-12-15',
    currency: 'STN',
    buyerReference: 'BUYER-419',
    seller: sample.invoice.seller,
    buyer: {
        ...sample.invoice.buyer,
        electronicAddress: { id: '0000000000', scheme: '9960' },
    },
    payment: { iban: 'DE02120300000000202051' },
    lines: [
        {
            name: 'Consulting',
            unitCode: 'HUR',
            quantity: '2',
            unitPrice: '80.00',
            tax: {
                category: 'E',
                rate: '0',
                exemptionReasonCode: 'VATEX-ES-N2',
            },
        },
    ],
} satisfies InvoiceInput)

function document(profile: InvoiceProfile) {
    return (
        <Document
            title="Invoice INV-2026-419"
            lang="en"
            creationDate="2026-12-01T09:30:00+01:00"
            eInvoice={{ invoice: addedCodes, profile }}
        >
            <Page>
                <Text>Invoice</Text>
            </Page>
        </Document>
    )
}

const snapshots = new Map(
    caseSnapshots().map(({ invoiceCase, xml }) => [
        invoiceCase.name,
        { invoiceCase, xml },
    ]),
)

function corpusCase(name: string): { invoiceCase: InvoiceCase; xml: string } {
    const snapshot = snapshots.get(name)
    if (snapshot === undefined) throw new Error(`No case ${name}`)
    return snapshot
}

async function reportOf(xml: string): Promise<XmlInvoiceValidationReport> {
    const validation = await validateXmlInvoice(xml)
    if (validation.status !== 'valid' && validation.status !== 'invalid')
        throw new Error(JSON.stringify(validation))
    return validation
}

function errorsOf({ findings }: XmlInvoiceValidationReport) {
    return [
        ...new Set(
            findings
                .filter(({ severity }) => severity === 'error')
                .map(({ rule }) => rule),
        ),
    ].toSorted()
}

describe('the codes that CEN 1.3.17 added', () => {
    test('are written in an invoice of EN 16931', async () => {
        const xml = invoiceToXml(addedCodes, { format: 'factur-x' })
        expect(xml).toContain('>STN<')
        expect(xml).toContain('schemeID="9960"')
        expect(xml).toContain('>VATEX-ES-N2<')
        expect(await reportOf(xml)).toMatchObject({
            status: 'valid',
            findings: [],
        })
        await expect(renderToIr(document('EN 16931'))).resolves.toBeDefined()
    })

    test.each(['xrechnung-cii', 'xrechnung-ubl'] as const)(
        'are still refused in %s',
        (format) => {
            let error: unknown
            try {
                invoiceToXml(addedCodes, { format })
            } catch (caught) {
                error = caught
            }
            expect(error).toBeInstanceOf(RentnerPdfError)
            expect(error).toMatchObject({
                code: 'INVOICE_INVALID',
                details: { validation: 'full' },
            })
            const { details } = error as RentnerPdfError
            for (const rule of ['BR-CL-04', 'BR-CL-22', 'BR-CL-25'])
                expect(details?.findings).toContain(rule)
        },
    )

    test('are still refused in a PDF with an XRechnung', async () => {
        await expect(renderToIr(document('XRECHNUNG'))).rejects.toMatchObject({
            code: 'INVOICE_INVALID',
        })
    })
})

describe('a received invoice', () => {
    test('with a withdrawn code is valid only as an XRechnung', async () => {
        const plain = corpusCase('cen-codes-withdrawn-en16931-cii')
        expect(errorsOf(await reportOf(plain.xml))).toEqual([
            'BR-CL-03',
            'BR-CL-04',
            'BR-CL-14',
            'BR-CL-25',
        ])
        const xrechnung = corpusCase('cen-codes-withdrawn-xrechnung-cii')
        expect(await reportOf(xrechnung.xml)).toMatchObject({
            status: 'valid',
            rules: 'XRechnung 3.0.2',
        })
    })

    test.each(['cii', 'ubl'])(
        'with a Greek VAT identifier stays valid in %s',
        async (syntax) => {
            const { invoiceCase, xml } = corpusCase(
                `code-lists-vat-prefix-greece-${syntax}`,
            )
            expect(xml).toMatch(/>EL\d+</)
            // The official artefacts 1.3.17 reject the prefix.
            expect(invoiceCase.expected.errors).toEqual(['BR-CO-09'])
            expect(await reportOf(xml)).toMatchObject({
                status: 'valid',
                rules: 'EN 16931',
                findings: [],
            })
        },
    )

    test('names the release of its rules in the report', async () => {
        const references = await Promise.all(
            ['en16931', 'xrechnung'].map(async (profile) => {
                const { xml } = corpusCase(
                    `cen-vat-prefix-letter-${profile}-ubl`,
                )
                const report = await createXmlInvoiceReport(
                    await validateXmlInvoice(xml),
                    xml,
                )
                return report.rules.reference
            }),
        )
        expect(references[0]).toContain('CEN validation artefacts 1.3.17')
        expect(references[1]).toContain('XRechnung configuration 3.0.2')
    })
})

describe('elements of newer CII versions', () => {
    const { xml } = corpusCase('cen-newer-cii-extended')

    test('leave a ZUGFeRD 2.6 EXTENDED invoice valid and are named', async () => {
        const report = await reportOf(xml)
        expect(report).toMatchObject({
            status: 'valid',
            profile: 'EXTENDED',
            findings: [],
        })
        expect(report.unchecked.map(({ code }) => code)).toEqual([
            'newer-elements',
            'profile-schema',
            'extended-rules',
            'unused-elements',
        ])
        expect(report.unchecked[0]!.message).toContain(
            'ram:ModelID in SpecifiedTradeProduct',
        )
    })

    test('are structure errors in an invoice of EN 16931', async () => {
        const plain = xml.replace(
            '#conformant#urn:factur-x.eu:1p0:extended',
            '',
        )
        const report = await reportOf(plain)
        expect(report).toMatchObject({ status: 'invalid', profile: 'EN 16931' })
        expect(errorsOf(report)).toContain('XSD-UNEXPECTED')
        expect(report.unchecked.map(({ code }) => code)).toEqual([
            'unused-elements',
        ])
    })

    test('do not change the price that the reader takes', async () => {
        const reading = await readXmlInvoice(xml)
        if (reading.status !== 'ready') throw new Error(reading.status)
        const { price } = reading.invoice.lines[0]!
        expect(price.netPrice?.value).toBe('82.5')
        expect(price.grossPrice?.value).toBe('85')
    })
})
