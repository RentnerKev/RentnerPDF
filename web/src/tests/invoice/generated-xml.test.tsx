// The full validation of the XML that RentnerPDF writes (#376): every sample
// of the Standards workflow passes in every output, and invoices that break
// a rule which the basic checks of the input miss fail with its rule ID.
// `generated-xml-runtimes.test.ts` covers the package in Node.js and a realm
// that loads the validation like a browser.
import { afterAll, describe, expect, test } from 'bun:test'
import { createElement as react } from 'react'
import {
    createEngine,
    createInvoice,
    type Engine,
    type InvoiceInput,
    type InvoiceProfile,
    invoiceToXml,
    type InvoiceXmlFormat,
    renderToIr,
    renderToIrSync,
    validateInvoice,
    validateXmlInvoice,
} from '../../index.ts'
import * as React from '../../react.ts'
import { renderToMarkup } from '../../react/render.ts'
import { eInvoiceSamples } from '../standards/e-invoices.tsx'
import {
    expectBroken,
    input,
    invoiceDocument,
    line,
    thrown,
} from './generated-xml.tsx'

const formats = [
    'factur-x',
    'xrechnung-cii',
    'xrechnung-ubl',
] as const satisfies readonly InvoiceXmlFormat[]

const engines: Engine[] = await Promise.all(
    (['native', 'wasm'] as const).map((backend) => createEngine({ backend })),
)
const [native, wasm] = engines as [Engine, Engine]
afterAll(() => Promise.all(engines.map((engine) => engine.close())))

/** The profile of the PDF whose XML is in `format`. */
function profileOf(format: InvoiceXmlFormat): InvoiceProfile {
    return format === 'factur-x' ? 'EN 16931' : 'XRECHNUNG'
}

describe('the XML that outputs write', () => {
    test('every sample of the Standards workflow passes the full rules', async () => {
        for (const { invoice, document } of eInvoiceSamples()) {
            for (const format of formats) {
                // eslint-disable-next-line no-await-in-loop -- one format at a time
                const validation = await validateXmlInvoice(
                    invoiceToXml(invoice, { format }),
                )
                expect(validation).toMatchObject({
                    status: 'valid',
                    findings: [],
                })
            }
            // eslint-disable-next-line no-await-in-loop -- one sample at a time
            expect(renderToIrSync(document)).toEqual(await renderToIr(document))
            // eslint-disable-next-line no-await-in-loop -- one sample at a time
            const pdf = await native.render(document)
            expect(new TextDecoder().decode(pdf.subarray(0, 5))).toBe('%PDF-')
        }
        const [{ document }] = eInvoiceSamples() as [
            ReturnType<typeof eInvoiceSamples>[number],
        ]
        expect(wasm.renderSync(document).byteLength).toBeGreaterThan(0)
    })

    test.each([
        [
            'BR-CL-14',
            'an unknown country',
            {
                seller: {
                    ...input.seller,
                    address: { ...input.seller.address, countryCode: 'ZZ' },
                },
            },
            formats,
        ],
        [
            'BR-CO-09',
            'a VAT identifier without its country',
            { seller: { ...input.seller, vatId: '123456789' } },
            formats,
        ],
        [
            'BR-CL-22',
            'an unknown exemption reason code',
            {
                lines: [
                    {
                        ...line,
                        tax: {
                            category: 'E',
                            rate: '0',
                            exemptionReasonCode: 'VATEX-EU-XYZ',
                        },
                    },
                ],
            },
            formats,
        ],
        [
            'BR-DE-18',
            'a malformed Skonto line',
            { paymentTerms: '#SKONTO#TAGE=abc#PROZENT=2.00#' },
            ['xrechnung-cii', 'xrechnung-ubl'],
        ],
    ] as const satisfies readonly (readonly [
        string,
        string,
        Partial<InvoiceInput>,
        readonly InvoiceXmlFormat[],
    ])[])('%s: %s fails where it applies', async (rule, _, changes, broken) => {
        const invoice = createInvoice({ ...input, ...changes })
        for (const profile of ['EN 16931', 'XRECHNUNG'] as const) {
            // The basic checks of the input do not know the rule.
            expect(validateInvoice(invoice, { profile })).toEqual([])
        }
        for (const format of formats) {
            function write() {
                return invoiceToXml(invoice, { format })
            }
            if (!(broken as readonly string[]).includes(format)) {
                expect(write()).toStartWith('<?xml')
                continue
            }
            expectBroken(thrown(write), rule)
            // A second output reports the kept findings again.
            expectBroken(thrown(write), rule)
        }
        const profile = profileOf(broken[0])
        const document = invoiceDocument(invoice, profile)
        expectBroken(
            thrown(() => renderToIrSync(document)),
            rule,
        )
        expectBroken(await renderToIr(document).catch((e: unknown) => e), rule)
        expectBroken(
            await native.render(document).catch((e: unknown) => e),
            rule,
        )
        expectBroken(
            await renderToMarkup(
                react(React.Document, {
                    title: 'Invoice',
                    lang: 'en',
                    creationDate: '2026-12-01T09:30:00+01:00',
                    eInvoice: { invoice, profile },
                }),
            ).catch((e: unknown) => e),
            rule,
        )
    })

    test('the basic rules of the input fail first, with its path', () => {
        const invoice = createInvoice({ ...input, dueDate: undefined })
        expect(
            thrown(() => invoiceToXml(invoice, { format: 'factur-x' })),
        ).toMatchObject({
            code: 'INVOICE_INVALID',
            path: 'dueDate',
            details: { rule: 'BR-CO-25', validation: 'basic' },
        })
    })

    test('warnings do not fail an output', async () => {
        const invoice = createInvoice({
            ...input,
            seller: {
                ...input.seller,
                contact: { ...input.seller.contact, telephone: 'call' },
            },
        })
        const xml = invoiceToXml(invoice, { format: 'xrechnung-cii' })
        const validation = await validateXmlInvoice(xml)
        expect(validation).toMatchObject({ status: 'valid' })
        expect(
            'findings' in validation &&
                validation.findings.map(({ rule, severity }) => [
                    rule,
                    severity,
                ]),
        ).toEqual([['BR-DE-27', 'warning']])
    })
})
