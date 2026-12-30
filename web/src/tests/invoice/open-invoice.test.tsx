// openInvoice(): the data, the validation, the report and the PDF of a
// received invoice, and what it says about files that are none.
import { afterEach, describe, expect, test } from 'bun:test'
import { createHash } from 'node:crypto'
import {
    configurePdf,
    Document,
    invoiceToXml,
    openInvoice,
    Page,
    readXmlInvoice,
    render,
    renderXmlInvoice,
    Text,
    validateInvoice,
    validateXmlInvoice,
    type InvoiceSource,
    type OpenedInvoice,
    type OpenInvoiceOptions,
    type RenderWarning,
} from '../../index.ts'
import { fixture, pdfText } from '../fixtures.ts'
import {
    extendedXml,
    invalidXml,
    minimumXml,
    warningXml,
} from '../react/Components/InvoiceView/invoice-validations.ts'
import { settle } from '../settle.ts'
import { eInvoiceSamples } from '../standards/e-invoices.tsx'

const xml = new Uint8Array(fixture('zugferd/factur-x.xml'))
const text = new TextDecoder().decode(xml)

/** A PDF with `src` under the name of an invoice, or without one. */
function pdfWith(src?: Uint8Array | string) {
    return render(
        <Document
            title="Invoice"
            attachments={
                src === undefined
                    ? []
                    : [
                          {
                              name: 'factur-x.xml',
                              src,
                              mimeType: 'text/xml',
                              description: 'Invoice',
                          },
                      ]
            }
        >
            <Page>
                <Text>Invoice</Text>
            </Page>
        </Document>,
    )
}

/** An invoice that must open. */
async function opened(
    source: InvoiceSource,
    options?: OpenInvoiceOptions,
): Promise<OpenedInvoice> {
    const received = await openInvoice(source, options)
    if (!received.invoice) throw new Error(received.message)
    return received
}

/** The code and the message for a file without an invoice. */
async function problemOf(source: InvoiceSource, options?: OpenInvoiceOptions) {
    const { invoice, code, message } = await openInvoice(source, options)
    expect(invoice).toBeUndefined()
    return [code, message]
}

function sha256(bytes: Uint8Array | string) {
    return createHash('sha256').update(bytes).digest('hex')
}

afterEach(() => configurePdf({}))

describe('a file with an invoice', () => {
    test('can be a PDF or XML, as a file, its bytes or a text', async () => {
        const pdf = await pdfWith(xml)
        const expected = await opened(text)
        const { invoice } = expected
        expect(invoice.number).toBe('RE-2026-0042')
        expect(invoice.totals.payableAmount).toBe('838.95')
        const cases: readonly (readonly [InvoiceSource, string | undefined])[] =
            [
                [new File([pdf], 'invoice.pdf'), 'factur-x.xml'],
                [new Blob([pdf]), 'factur-x.xml'],
                [pdf, 'factur-x.xml'],
                [new Uint8Array(pdf).buffer, 'factur-x.xml'],
                [new File([text], 'invoice.xml'), 'invoice.xml'],
                [new Blob([text]), undefined],
                [xml, undefined],
                [new Uint8Array(xml).buffer, undefined],
            ]
        for (const [source, name] of cases) {
            // eslint-disable-next-line no-await-in-loop -- one engine
            const received = await opened(source)
            expect(received.invoice).toEqual(invoice)
            expect(received.xmlInvoice).toEqual(expected.xmlInvoice)
            expect(received.xml).toEqual(xml)
            expect(received.fileName).toBe(name)
        }
        expect(expected.xml).toBe(text)
    })

    test('keeps its XML when the bytes change, also those of a Buffer', async () => {
        for (const source of [Buffer.from(xml), new Uint8Array(xml)]) {
            // eslint-disable-next-line no-await-in-loop -- one engine
            const received = await opened(source)
            source.fill(0)
            expect(received.xml).toEqual(xml)
            if (typeof received.xml !== 'string') received.xml.fill(0)
            // eslint-disable-next-line no-await-in-loop -- one engine
            const { valid } = await received.validate()
            expect(valid).toBe(true)
        }
    })

    test('the name of the XML can be given', async () => {
        const { fileName, toReport } = await opened(xml, { fileName: 'a.xml' })
        expect(fileName).toBe('a.xml')
        expect((await toReport()).file.name).toBe('a.xml')
    })

    test('each value has its place in the XML', async () => {
        const { xmlInvoice } = await opened(xml)
        expect(xmlInvoice.number).toMatchObject({
            value: 'RE-2026-0042',
            path: '/rsm:CrossIndustryInvoice[1]/rsm:ExchangedDocument[1]/ram:ID[1]',
        })
        expect(xmlInvoice.number?.line).toBeGreaterThan(1)
    })
})

/** Without the spaces of an account and the trailing zeros of a decimal. */
function plain(value: unknown, path: string): unknown {
    if (typeof value !== 'string') return value
    if (/payment\.(?!accountName|reference)/.test(path))
        return value.replaceAll(' ', '')
    return /^-?\d+\.\d+$/.test(value) ? String(Number(value)) : value
}

/** Every value of `written` that `received` does not have at the same path. */
function missing(written: unknown, received: unknown, path = ''): string[] {
    if (written === undefined) return []
    // The XML gives this reason only in the breakdown of the VAT, and no rate
    // for what is outside of its scope.
    if (/^(?:lines|charges|allowances)\..+\.exemptionReason/.test(path))
        return []
    if (path.endsWith('.tax.rate') && written === '0' && !received) return []
    if (typeof written !== 'object' || written === null)
        return plain(written, path) === plain(received, path)
            ? []
            : [`${path}: ${JSON.stringify([written, received])}`]
    return Object.entries(written).flatMap(([name, value]) =>
        missing(
            value,
            typeof received === 'object' && received !== null
                ? Reflect.get(received, name)
                : undefined,
            path === '' ? name : `${path}.${name}`,
        ),
    )
}

describe('the data', () => {
    const samples = eInvoiceSamples()

    test.each(['xrechnung-cii', 'xrechnung-ubl', 'factur-x'] as const)(
        'has the names and values of createInvoice() in %s',
        async (format) => {
            let compared = 0
            for (const { name, invoice } of samples) {
                const {
                    // The default of the lines, and a part of the totals.
                    tax: _tax,
                    prepaidAmount: _prepaidAmount,
                    totals,
                    ...fields
                } = invoice
                // The XML leaves out what is zero, such as the charges.
                const stated = Object.entries(totals).filter(
                    ([, amount]) => amount !== '0.00',
                )
                const written = {
                    ...fields,
                    totals: Object.fromEntries(stated),
                }
                const profile = format === 'factur-x' ? 'EN 16931' : 'XRECHNUNG'
                if (validateInvoice(invoice, { profile }).length > 0) continue
                // eslint-disable-next-line no-await-in-loop -- names the sample that fails
                const received = await opened(invoiceToXml(invoice, { format }))
                expect(received.invoice.profile).toBe(profile)
                expect({
                    name,
                    missing: missing(written, received.invoice),
                }).toEqual({ name, missing: [] })
                compared += 1
            }
            expect(compared).toBeGreaterThan(5)
        },
    )

    test('a missing or empty value is undefined, and its group is there', async () => {
        const { invoice } = await opened(
            `<rsm:CrossIndustryInvoice xmlns:rsm="urn:un:unece:uncefact:data:standard:CrossIndustryInvoice:100" xmlns:ram="urn:un:unece:uncefact:data:standard:ReusableAggregateBusinessInformationEntity:100">
                <rsm:ExchangedDocument><ram:ID/></rsm:ExchangedDocument>
                <rsm:SupplyChainTradeTransaction>
                    <ram:IncludedSupplyChainTradeLineItem/>
                </rsm:SupplyChainTradeTransaction>
            </rsm:CrossIndustryInvoice>`,
        )
        expect(invoice.number).toBeUndefined()
        expect(invoice.type).toBeUndefined()
        expect(invoice.seller.address.city).toBeUndefined()
        expect(invoice.totals.payableAmount).toBeUndefined()
        expect(invoice.payment).toBeUndefined()
        expect(invoice.delivery).toBeUndefined()
        expect(invoice.lines).toHaveLength(1)
        expect(invoice.lines[0]?.tax.rate).toBeUndefined()
        expect([invoice.notes, invoice.charges]).toEqual([[], []])
    })

    test('a wrong value stays as the XML has it', async () => {
        const { invoice, validate } = await opened(
            text.replace(/(<ram:DuePayableAmount>)[^<]+/, '$1eight'),
        )
        expect(invoice.totals.payableAmount).toBe('eight')
        expect((await validate()).valid).toBe(false)
    })

    test('says what kind of invoice it is', async () => {
        const kinds = await Promise.all(
            ['380', '389', '381', '261', '502', '503', '384'].map(
                async (code) => {
                    const { invoice } = await opened(
                        text.replace(
                            '<ram:TypeCode>380<',
                            `<ram:TypeCode>${code}<`,
                        ),
                    )
                    return [invoice.typeCode, invoice.type]
                },
            ),
        )
        expect(kinds).toEqual([
            ['380', 'invoice'],
            ['389', 'invoice'],
            ['381', 'credit-note'],
            ['261', 'credit-note'],
            ['502', 'credit-note'],
            ['503', 'credit-note'],
            ['384', 'corrected-invoice'],
        ])
        const { invoice } = await opened(invalidXml())
        expect(invoice.type).toBe('credit-note')
    })

    test('a price for several units says for how many', async () => {
        const [line] = (await opened(text)).invoice.lines
        expect(line?.priceBaseQuantity).toBeUndefined()
        const creditNote = new TextDecoder().decode(
            fixture('e-invoices/all-fields-credit-note.cii.xml'),
        )
        for (const [quantity, expected] of [
            ['100', '100'],
            ['1.00', undefined],
            // A number would round it to 1.
            ['1.0000000000000001', '1.0000000000000001'],
        ]) {
            // eslint-disable-next-line no-await-in-loop -- one invoice after the other
            const { invoice } = await opened(
                creditNote.replace(
                    '<ram:BasisQuantity unitCode="C62">1<',
                    `<ram:BasisQuantity unitCode="C62">${quantity}<`,
                ),
            )
            expect(invoice.lines[0]?.unitPrice).toBe('100.00')
            expect(invoice.lines[0]?.priceBaseQuantity).toBe(expected)
        }
    })
})

describe('the validation', () => {
    test('splits errors and warnings', async () => {
        const valid = await (await opened(xml)).validate()
        expect(valid).toEqual({
            valid: true,
            errors: [],
            warnings: [],
            unchecked: [expect.objectContaining({ code: 'unused-elements' })],
            message: undefined,
        })
        const warned = await (await opened(warningXml())).validate()
        expect([warned.valid, warned.errors]).toEqual([true, []])
        expect(warned.warnings.map(({ rule }) => rule)).toEqual(['BR-CL-21'])
        const wrong = await (await opened(invalidXml())).validate()
        expect(wrong.valid).toBe(false)
        expect(wrong.errors.map(({ rule }) => rule)).toContain('BR-CO-03')
        expect(wrong.warnings.map(({ rule }) => rule)).toEqual(['BR-51'])
    })

    test('says what it did not check', async () => {
        const minimum = await (await opened(minimumXml())).validate()
        expect(minimum).toMatchObject({ valid: false, errors: [] })
        expect(minimum.message).toContain('MINIMUM')
        const extended = await (await opened(extendedXml())).validate()
        expect(extended.unchecked.map(({ code }) => code)).toContain(
            'extended-rules',
        )
    })
})

describe('the report and the PDF', () => {
    test('belong to the invoice that was opened', async () => {
        const bytes = new Uint8Array(xml)
        const { validate, toReport, toPdf, ...received } = await opened(bytes)
        bytes.fill(32)
        if (typeof received.xml !== 'string') received.xml.fill(32)
        expect((await validate()).valid).toBe(true)
        const report = await toReport()
        expect(report).toMatchObject({
            status: 'valid',
            file: { name: null, size: xml.byteLength, sha256: sha256(xml) },
        })
        const pdf = await toPdf({ locale: 'de' })
        const expected = await renderXmlInvoice(xml, {
            fileName: 'invoice.xml',
            locale: 'de',
        })
        expect(Buffer.compare(pdf, expected)).toBe(0)
    })

    test('an unknown option of the PDF gives a warning', async () => {
        const warnings: RenderWarning[] = []
        configurePdf({ onWarning: (warning) => warnings.push(warning) })
        const { toPdf } = await opened(xml)
        await toPdf({ local: 'de' } as object)
        expect(warnings).toEqual([
            {
                code: 'UNKNOWN_OPTION',
                message: '`local` is no option of toPdf() and has no effect',
                suggestion: 'locale',
            },
        ])
    })
})

describe('a file without an invoice', () => {
    test('gives a code and a message', async () => {
        const pdf = await pdfWith(xml)
        const encrypted = await render(
            <Document title="Invoice">
                <Page>
                    <Text>Invoice</Text>
                </Page>
            </Document>,
            { encryption: { userPassword: 'secret' } },
        )
        expect(await problemOf(await pdfWith())).toEqual([
            'NO_INVOICE',
            'The PDF contains no electronic invoice',
        ])
        expect(await problemOf(encrypted)).toEqual([
            'ENCRYPTED',
            'The PDF is protected with a password or restricted permissions, so its invoice cannot be read',
        ])
        expect(await problemOf(pdf.subarray(0, 60))).toEqual([
            'UNREADABLE',
            'The PDF is damaged and cannot be read',
        ])
        expect(await problemOf(pdfText(pdf))).toEqual([
            'UNREADABLE',
            'The PDF was read as text, which damages it: open the file or its bytes',
        ])
        expect(await problemOf(await pdfWith('<broken'))).toEqual([
            'UNREADABLE',
            expect.stringMatching(
                /^The XML of the invoice cannot be read: .+ \(line 1, column \d+\)$/,
            ),
        ])
        for (const source of [
            fixture('images/rgb.png'),
            new Uint8Array(),
            '',
            'invoice.xml',
            new Blob(['<!DOCTYPE html><html><body>404</body></html>']),
        ])
            // eslint-disable-next-line no-await-in-loop -- one file after the other
            expect(await problemOf(source)).toEqual([
                'NO_INVOICE',
                'The file is neither a PDF nor the XML of an invoice',
            ])
        const order =
            '<rsm:CrossIndustryDocument xmlns:rsm="urn:ferd:CrossIndustryDocument:invoice:1p0"/>'
        for (const source of [order, await pdfWith(order)])
            // eslint-disable-next-line no-await-in-loop -- one file after the other
            expect(await problemOf(source)).toEqual([
                'UNSUPPORTED',
                'The XML is no invoice in the format of EN 16931 (CII or UBL 2.1)',
            ])
        expect(
            await problemOf(xml, { limits: { maxInputBytes: 100 } }),
        ).toEqual(['LIMIT_EXCEEDED', 'The XML is larger than 100 bytes'])
        configurePdf({ limits: { maxAssetBytes: 100 } })
        expect(await problemOf(pdf)).toEqual([
            'LIMIT_EXCEEDED',
            expect.stringMatching(/^The PDF has \d+ bytes, the limit is 100/),
        ])
    })

    test('a wrong call and an abort still reject', async () => {
        for (const source of [undefined, null, 42, {}])
            expect(
                // eslint-disable-next-line no-await-in-loop -- one call after the other
                String(await settle(openInvoice(source as never))),
            ).toBe(
                'TypeError: openInvoice() takes a PDF or an XML file: a File, a Blob, its bytes or, for XML, a string',
            )
        const pdf = await pdfWith(xml)
        for (const source of [xml, pdf])
            expect(
                // eslint-disable-next-line no-await-in-loop -- one call after the other
                await settle(
                    openInvoice(source, { signal: AbortSignal.abort() }),
                ),
            ).toMatchObject({ code: 'ABORTED' })
        const controller = new AbortController()
        const opening = settle(openInvoice(pdf, { signal: controller.signal }))
        controller.abort()
        expect(await opening).toMatchObject({ code: 'ABORTED' })
    })
})

test('the functions for XML name openInvoice() when they get a PDF', async () => {
    const pdf = await pdfWith(xml)
    const message =
        'This is a PDF, not XML: open it with openInvoice(), or take the XML out with getInvoiceFile()'
    for (const source of [pdf, pdfText(pdf)])
        for (const read of [readXmlInvoice, validateXmlInvoice])
            // eslint-disable-next-line no-await-in-loop -- one function after the other
            expect(await read(source)).toMatchObject({
                status: 'unreadable',
                message,
            })
})
