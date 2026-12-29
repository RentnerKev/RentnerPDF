import { describe, expect, test } from 'bun:test'
import {
    type InvoiceLineAllowance,
    type InvoicePartyInput,
    type InvoiceTax,
    invoiceToXml,
    type InvoiceXmlFormat,
    readXmlInvoice,
    type XmlInvoice,
    type XmlInvoiceValue,
} from '../../index.ts'
import { invoiceTypeCodes } from '../../invoice/codes.ts'
import { readXmlInvoiceFrom } from '../../invoice/read-xml-invoice.ts'
import { itemRate } from '../../invoice/vat-categories.ts'
import { fixture } from '../fixtures.ts'
import { eInvoiceSamples } from '../standards/e-invoices.tsx'

async function invoiceOf(xml: string | Uint8Array): Promise<XmlInvoice> {
    const reading = await readXmlInvoice(xml)
    if (reading.status !== 'ready') throw new Error(JSON.stringify(reading))
    return reading.invoice
}

function text(bytes: Uint8Array) {
    return new TextDecoder().decode(bytes)
}

function isValue(node: object): node is XmlInvoiceValue {
    return typeof (node as { readonly text?: unknown }).text === 'string'
}

/** Every value of the model with the key that holds it. */
function valuesOf(
    node: unknown,
    key = '',
    found: (readonly [string, XmlInvoiceValue])[] = [],
): readonly (readonly [string, XmlInvoiceValue])[] {
    if (Array.isArray(node)) for (const item of node) valuesOf(item, key, found)
    else if (typeof node === 'object' && node !== null) {
        if (isValue(node)) found.push([key, node])
        for (const [name, child] of Object.entries(node))
            valuesOf(child, name, found)
    }
    return found
}

/** The model with each value as its trimmed text and without locations. */
function plain(node: unknown): unknown {
    if (Array.isArray(node)) return node.map(plain)
    if (typeof node !== 'object' || node === null) return node
    if (isValue(node)) return node.value
    return Object.fromEntries(
        Object.entries(node)
            .filter(([key]) => !['line', 'column', 'path'].includes(key))
            .map(([key, child]) => [key, plain(child)]),
    )
}

const references: Readonly<Record<string, string>> = {
    amp: '&',
    lt: '<',
    gt: '>',
    quot: '"',
    apos: "'",
}
function unescape(written: string) {
    return written.replace(
        /&(\w+);/g,
        (_, name: string) => references[name] ?? '',
    )
}
/** `name` as a literal in a regular expression. */
function escape(name: string) {
    return name.replace(/[\\^$.*+?()[\]{}|-]/g, '\\$&')
}

/**
 * Checks the text, line, column and last step of the path of every value
 * against the XML, which needs no CDATA or character references for it.
 */
function expectLocated(xml: string, invoice: XmlInvoice): void {
    const lineStarts = [0]
    for (const { index } of xml.matchAll(/\r\n?|\n/g))
        lineStarts.push(index + (xml.startsWith('\r\n', index) ? 2 : 1))
    for (const [, value] of valuesOf(invoice)) {
        const steps = value.path.split('/')
        const attribute = steps.at(-1)?.startsWith('@')
            ? steps.pop()!.slice(1)
            : undefined
        const name = escape(steps.at(-1)!.replace(/\[\d+\]$/, ''))
        const rest = xml.slice(lineStarts[value.line - 1]! + value.column - 1)
        const written =
            attribute === undefined
                ? (new RegExp(`^<${name}(?:\\s[^>]*)?>([^<]*)</${name}>`).exec(
                      rest,
                  )?.[1] ??
                  (new RegExp(`^<${name}(?:\\s[^>]*)?/>`).test(rest)
                      ? ''
                      : undefined))
                : new RegExp(
                      `^<${name}\\s[^>]*?(?<=\\s)${escape(attribute)}\\s*=\\s*"([^"]*)"`,
                  ).exec(rest)?.[1]
        expect([value.path, written && unescape(written)]).toEqual([
            value.path,
            value.text,
        ])
    }
}

const roles: Readonly<Record<string, string>> = {
    seller: 'party',
    buyer: 'party',
    payee: 'party',
    taxRepresentative: 'party',
    allowances: 'allowanceCharge',
    charges: 'allowanceCharge',
    invoicingPeriod: 'period',
}

/**
 * The fields of the model, by group and key: `party.name` for the name of
 * any party, and `value.currency` for the currency of any amount.
 */
function fieldsOf(
    node: object,
    group: string,
    fields: Map<string, boolean>,
): Map<string, boolean> {
    function record(field: string, defined: boolean) {
        fields.set(field, (fields.get(field) ?? false) || defined)
    }
    for (const [key, child] of Object.entries(node)) {
        if (['line', 'column', 'path', 'value', 'text'].includes(key)) {
            if (typeof child === 'object') record(`${group}.${key}`, true)
            continue
        }
        const field = isValue(node) ? `value.${key}` : `${group}.${key}`
        const items: readonly unknown[] = Array.isArray(child) ? child : [child]
        record(
            field,
            items.length > 0 && items.every((item) => item !== undefined),
        )
        for (const item of items)
            if (typeof item === 'object' && item !== null)
                fieldsOf(item, roles[key] ?? key, fields)
    }
    return fields
}

const facturX = fixture('zugferd/factur-x.xml')

const formats: readonly InvoiceXmlFormat[] = [
    'factur-x',
    'xrechnung-cii',
    'xrechnung-ubl',
]

/** The values that the model has for a party of `createInvoice()`. */
function party(input: Partial<InvoicePartyInput>) {
    return {
        name: input.name,
        vatId: input.vatId,
        ids: input.id === undefined ? [] : [input.id],
        legalRegistrationId: input.legalRegistrationId,
        electronicAddress: input.electronicAddress?.id,
        address: input.address,
        contact: input.contact,
    }
}

/** The VAT of a line, allowance or charge; only the breakdown has a reason. */
function itemTax(tax: InvoiceTax) {
    return { category: tax.category, rate: itemRate(tax) }
}

/** An allowance or charge as the XML has it. */
function entry(input: InvoiceLineAllowance, chargeIndicator: string) {
    const { amount, percentage, baseAmount, reason, reasonCode } = input
    return {
        chargeIndicator,
        amount,
        percentage,
        baseAmount,
        reason,
        reasonCode,
    }
}

/** The values of the model without what differs between the syntaxes. */
function comparable(invoice: XmlInvoice): Record<string, unknown> {
    return JSON.parse(
        JSON.stringify(
            { ...invoice, syntax: undefined },
            (key, value: unknown) =>
                [
                    'text',
                    'line',
                    'column',
                    'path',
                    'format',
                    'currency',
                    'subjectCode',
                ].includes(key)
                    ? undefined
                    : value,
        ),
    ) as Record<string, unknown>
}

const creditNoteCases = [
    ['cii', 'e-invoices/all-fields-credit-note.cii.xml'],
    ['ubl', 'e-invoices/all-fields-credit-note.ubl.xml'],
] as const

/** The credit notes with every supported field, read by syntax. */
const creditNotes = Object.fromEntries(
    await Promise.all(
        creditNoteCases.map(async ([syntax, path]) => {
            const bytes = fixture(path)
            return [
                syntax,
                { xml: text(bytes), invoice: await invoiceOf(bytes) },
            ] as const
        }),
    ),
) as Record<
    (typeof creditNoteCases)[number][0],
    { xml: string; invoice: XmlInvoice }
>

describe('the invoice data of the XML', () => {
    test('has the values of the Factur-X fixture where the XML has them', async () => {
        const invoice = await invoiceOf(facturX)
        expect(plain(invoice)).toMatchObject({
            syntax: 'cii',
            profile: 'EN 16931',
            specificationId: 'urn:cen.eu:en16931:2017',
            businessProcessId: undefined,
            number: 'RE-2026-0042',
            typeCode: '380',
            issueDate: '2026-12-01',
            currency: 'EUR',
            seller: {
                name: 'Muster IT GmbH',
                vatId: 'DE123456789',
                taxRegistrationId: undefined,
                ids: [],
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
                address: {
                    line1: 'Beispielweg 2',
                    postalCode: '54321',
                    city: 'Beispielstadt',
                    countryCode: 'DE',
                },
            },
            payee: undefined,
            lines: [
                {
                    id: '1',
                    quantity: '1',
                    netAmount: '450.00',
                    price: { netPrice: '450.00' },
                    tax: { category: 'S', rate: '19', scheme: 'VAT' },
                    item: { name: 'IT-Wartungsvertrag Dezember 2026' },
                },
                {
                    id: '2',
                    quantity: '3',
                    netAmount: '255.00',
                    price: { netPrice: '85.00' },
                    item: { name: 'Einrichtung Firewall, Stunden' },
                },
            ],
            totals: {
                lineNetAmount: '705.00',
                taxExclusive: '705.00',
                taxTotal: '133.95',
                taxInclusive: '838.95',
                prepaidAmount: undefined,
                payableAmount: '838.95',
            },
        })
        expect(invoice.number).toEqual({
            value: 'RE-2026-0042',
            text: 'RE-2026-0042',
            line: 10,
            column: 9,
            path: '/rsm:CrossIndustryInvoice[1]/rsm:ExchangedDocument[1]/ram:ID[1]',
        })
        expect(invoice.issueDate).toMatchObject({
            value: '2026-12-01',
            text: '20261201',
            format: {
                value: '102',
                path: '/rsm:CrossIndustryInvoice[1]/rsm:ExchangedDocument[1]/ram:IssueDateTime[1]/udt:DateTimeString[1]/@format',
            },
        })
        expect(invoice.lines[1]?.quantity?.unitCode?.value).toBe('HUR')
        expect(invoice.lines[1]?.path).toBe(
            '/rsm:CrossIndustryInvoice[1]/rsm:SupplyChainTradeTransaction[1]/ram:IncludedSupplyChainTradeLineItem[2]',
        )
        expectLocated(text(facturX), invoice)
    })

    test('has what the invoices of the package contain', async () => {
        for (const { invoice } of eInvoiceSamples())
            for (const format of formats) {
                const xml = invoiceToXml(invoice, { format })
                // eslint-disable-next-line no-await-in-loop -- one reading per format, in order
                const read = await invoiceOf(xml)
                const ubl = format === 'xrechnung-ubl'
                const credit = invoice.type === 'credit-note'
                expect([invoice.number, format, plain(read)]).toMatchObject([
                    invoice.number,
                    format,
                    {
                        syntax: ubl
                            ? credit
                                ? 'ubl-credit-note'
                                : 'ubl-invoice'
                            : 'cii',
                        profile:
                            format === 'factur-x' ? 'EN 16931' : 'XRECHNUNG',
                        number: invoice.number,
                        typeCode: invoiceTypeCodes[invoice.type],
                        precedingInvoices: [...invoice.precedingInvoices],
                        issueDate: invoice.issueDate,
                        dueDate: invoice.dueDate,
                        currency: invoice.currency,
                        buyerReference: invoice.buyerReference,
                        paymentTerms: invoice.paymentTerms,
                        notes: invoice.notes.map((content) => ({ content })),
                        seller: {
                            ...party(invoice.seller),
                            taxRegistrationId: invoice.seller.taxRegistrationId,
                        },
                        buyer: party(invoice.buyer),
                        delivery:
                            invoice.deliveryDate === undefined
                                ? undefined
                                : {
                                      date: invoice.deliveryDate,
                                      address: invoice.delivery?.address,
                                  },
                        payment: {
                            means: [
                                {
                                    typeCode: invoice.payment?.meansCode,
                                    creditTransfer:
                                        invoice.payment?.meansCode === '59'
                                            ? undefined
                                            : {
                                                  accountId:
                                                      invoice.payment?.iban,
                                              },
                                },
                            ],
                        },
                        allowances: invoice.allowances.map((allowance) => ({
                            ...entry(allowance, 'false'),
                            tax: itemTax(allowance.tax),
                        })),
                        charges: invoice.charges.map((charge) => ({
                            ...entry(charge, 'true'),
                            tax: itemTax(charge.tax),
                        })),
                        taxBreakdown: invoice.taxBreakdown.map((subtotal) => ({
                            tax: { ...subtotal.tax },
                            taxableAmount: subtotal.taxableAmount,
                            taxAmount: subtotal.taxAmount,
                        })),
                        totals: {
                            ...invoice.totals,
                            // The XML leaves out the totals that say nothing.
                            allowanceTotal:
                                invoice.allowances.length === 0
                                    ? undefined
                                    : invoice.totals.allowanceTotal,
                            chargeTotal:
                                invoice.charges.length === 0
                                    ? undefined
                                    : invoice.totals.chargeTotal,
                            prepaidAmount: invoice.prepaidAmount,
                        },
                        lines: invoice.lines.map((line) => ({
                            id: line.id,
                            quantity: line.quantity,
                            netAmount: line.netAmount,
                            price: { netPrice: line.unitPrice },
                            allowances: line.allowances.map((allowance) =>
                                entry(allowance, 'false'),
                            ),
                            charges: line.charges.map((charge) =>
                                entry(charge, 'true'),
                            ),
                            tax: itemTax(line.tax),
                            item: { name: line.name },
                        })),
                    },
                ])
                expect(
                    read.lines.map((line) => line.quantity?.unitCode?.value),
                ).toEqual(invoice.lines.map((line) => line.unitCode))
                expect(read.seller?.electronicAddress?.scheme?.value).toBe(
                    invoice.seller.electronicAddress?.scheme,
                )
                expect(read.totals.taxTotal?.currency?.value).toBe(
                    invoice.currency,
                )
                expectLocated(xml, read)
            }
    })

    describe('of the credit notes with every supported field', () => {
        test.each(creditNoteCases)('%s gives each field a value', (syntax) => {
            const fields = fieldsOf(
                creditNotes[syntax].invoice,
                'invoice',
                new Map(),
            )
            const absent = [...fields]
                .filter(([, defined]) => !defined)
                .map(([field]) => field)
                .toSorted()
            // UBL has neither subject codes of notes nor formats of dates.
            expect(absent).toEqual(
                syntax === 'ubl' ? ['notes.subjectCode', 'value.format'] : [],
            )
        })

        // The XML reader's own test reads every element and attribute of
        // these fixtures into a value (core/src/invoice/tests.rs).
        test.each(creditNoteCases)('%s locates every value', (syntax) => {
            const { xml, invoice } = creditNotes[syntax]
            expectLocated(xml, invoice)
        })

        test('are the same in CII and UBL', () => {
            const fromCii = comparable(creditNotes.cii.invoice)
            const fromUbl = comparable(creditNotes.ubl.invoice)
            // BT-8 uses the code lists of each syntax: 29 and 35 for the date of the invoice.
            expect(creditNotes.cii.invoice.taxPointDateCode?.value).toBe('29')
            expect(creditNotes.ubl.invoice.taxPointDateCode?.value).toBe('35')
            expect(fromUbl).toEqual({
                ...fromCii,
                taxPointDateCode: fromUbl['taxPointDateCode'],
            })
        })
    })
})

function cii(profile: string, body: string, encoding = 'UTF-8') {
    return `<?xml version="1.0" encoding="${encoding}"?>
<CrossIndustryInvoice xmlns="urn:un:unece:uncefact:data:standard:CrossIndustryInvoice:100" xmlns:a="urn:un:unece:uncefact:data:standard:ReusableAggregateBusinessInformationEntity:100">
    <ExchangedDocumentContext><a:GuidelineSpecifiedDocumentContextParameter><a:ID>${profile}</a:ID></a:GuidelineSpecifiedDocumentContextParameter></ExchangedDocumentContext>
    ${body}
</CrossIndustryInvoice>`
}

describe('the invoice data of CII', () => {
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
            ['urn:example:profile', undefined],
            // Only the identifiers of the specifications, not similar ones.
            ['urn:custom:basic', undefined],
            ['urn:custom:not-xrechnung', undefined],
            ['urn:xeinkauf.de:kosit:xrechnung_not-a-version', undefined],
        ] as const) {
            // eslint-disable-next-line no-await-in-loop -- one reading per identifier
            const invoice = await invoiceOf(cii(identifier, ''))
            expect([identifier, invoice.profile]).toEqual([identifier, profile])
            expect(invoice.specificationId?.value).toBe(identifier)
        }
    })

    test('keeps the prefixes of the XML in paths and empty elements as values', async () => {
        const invoice = await invoiceOf(
            cii(
                'x',
                '<ExchangedDocument><a:ID/><a:TypeCode> 380 </a:TypeCode></ExchangedDocument>',
            ),
        )
        expect(invoice.path).toBe('/CrossIndustryInvoice[1]')
        expect(invoice.number).toEqual({
            value: '',
            text: '',
            line: 4,
            column: 24,
            path: '/CrossIndustryInvoice[1]/ExchangedDocument[1]/a:ID[1]',
        })
        expect(invoice.typeCode).toMatchObject({ value: '380', text: ' 380 ' })
    })

    test('takes the VAT in the currency of the invoice and leaves out what is absent', async () => {
        const invoice = await invoiceOf(
            cii(
                'urn:factur-x.eu:1p0:minimum',
                `<SupplyChainTradeTransaction><a:ApplicableHeaderTradeSettlement>
                    <a:InvoiceCurrencyCode> CHF </a:InvoiceCurrencyCode>
                    <a:SpecifiedTradeSettlementHeaderMonetarySummation>
                        <a:TaxTotalAmount currencyID="EUR">8.50</a:TaxTotalAmount>
                        <a:TaxTotalAmount currencyID="CHF">8.10</a:TaxTotalAmount>
                        <a:TotalPrepaidAmount>50.00</a:TotalPrepaidAmount>
                    </a:SpecifiedTradeSettlementHeaderMonetarySummation>
                </a:ApplicableHeaderTradeSettlement></SupplyChainTradeTransaction>`,
            ),
        )
        expect(plain(invoice)).toMatchObject({
            currency: 'CHF',
            number: undefined,
            seller: undefined,
            delivery: undefined,
            lines: [],
            payment: {
                means: [],
                remittanceInformation: undefined,
                directDebit: undefined,
            },
            totals: {
                taxExclusive: undefined,
                taxTotal: '8.10',
                taxTotalInTaxCurrency: '8.50',
                prepaidAmount: '50.00',
                payableAmount: undefined,
            },
        })
    })

    test('reads other encodings than UTF-8', async () => {
        const body =
            '<ExchangedDocument><a:ID>Käufer 1</a:ID></ExchangedDocument>'
        const utf16 = `\uFEFF${cii('x', body, 'UTF-16')}`
        for (const bytes of [
            Buffer.from(cii('x', body, 'ISO-8859-1'), 'latin1'),
            Buffer.from(utf16, 'utf16le'),
            Buffer.from(utf16, 'utf16le').swap16(),
            Buffer.from(`\uFEFF${cii('x', body)}`),
        ])
            // eslint-disable-next-line no-await-in-loop -- one reading per encoding
            expect((await invoiceOf(bytes)).number?.value).toBe('Käufer 1')
        expect((await invoiceOf(`\uFEFF${cii('x', body)}`)).number?.value).toBe(
            'Käufer 1',
        )
    })
})

test('a UBL invoice without content has no values', async () => {
    const invoice = await invoiceOf(
        '<Invoice xmlns="urn:oasis:names:specification:ubl:schema:xsd:Invoice-2"/>',
    )
    expect(invoice).toMatchObject({
        syntax: 'ubl-invoice',
        profile: undefined,
        number: undefined,
        seller: undefined,
        lines: [],
        line: 1,
        column: 1,
        path: '/Invoice[1]',
    })
    expect(valuesOf(invoice)).toEqual([])
})

test('XML of another kind is unsupported', async () => {
    for (const xml of [
        '<rsm:CrossIndustryDocument xmlns:rsm="urn:ferd:CrossIndustryDocument:invoice:1p0"/>',
        '<rsm:SCRDMCCBDACIOMessageStructure xmlns:rsm="urn:un:unece:uncefact:data:SCRDMCCBDACIOMessageStructure:100"/>',
        '<Order xmlns="urn:oasis:names:specification:ubl:schema:xsd:Order-2"/>',
        '<CreditNote xmlns="urn:oasis:names:specification:ubl:schema:xsd:Invoice-2"/>',
        '<CrossIndustryInvoice/>',
        '<Invoice/>',
    ])
        // eslint-disable-next-line no-await-in-loop -- one reading per document
        expect(await readXmlInvoice(xml)).toEqual({ status: 'unsupported' })
})

describe('XML that the reader refuses', () => {
    test('is unreadable with the reason and position', async () => {
        for (const [xml, expected] of [
            [
                '',
                {
                    reason: 'syntax',
                    message: 'The document has no root element',
                    line: 1,
                    column: 1,
                },
            ],
            [
                '<CrossIndustryInvoice>',
                {
                    reason: 'syntax',
                    message: 'The element CrossIndustryInvoice is not closed',
                    line: 1,
                    column: 23,
                },
            ],
            [
                '<!DOCTYPE a [<!ENTITY b "c">]><a>&b;</a>',
                {
                    reason: 'doctype',
                    message: 'Document type declarations are not allowed',
                    line: 1,
                    column: 1,
                },
            ],
            [
                Buffer.from(cii('x', '', 'x-unknown')),
                {
                    reason: 'encoding',
                    message: 'The encoding x-unknown is not supported',
                    encoding: 'x-unknown',
                },
            ],
            [
                Buffer.from(cii('ä', ''), 'latin1'),
                {
                    reason: 'encoding',
                    message: 'The XML is not valid UTF-8',
                },
            ],
        ] as const)
            // eslint-disable-next-line no-await-in-loop -- one reading per document
            expect(await readXmlInvoice(xml)).toEqual({
                status: 'unreadable',
                ...expected,
            })
    })

    test('refuses the multi-byte encodings of Chinese, Japanese and Korean', async () => {
        // 請求書 (invoice) in Shift_JIS.
        const shiftJis = Buffer.from([0x90, 0xbf, 0x8b, 0x81, 0x8f, 0x91])
        const [head, tail] = cii(
            'x',
            '<ExchangedDocument><a:ID>|</a:ID></ExchangedDocument>',
            'Shift_JIS',
        ).split('|')
        expect(
            await readXmlInvoice(
                Buffer.concat([
                    Buffer.from(head!),
                    shiftJis,
                    Buffer.from(tail!),
                ]),
            ),
        ).toEqual({
            status: 'unreadable',
            reason: 'encoding',
            message: 'The encoding Shift_JIS is not supported',
            encoding: 'Shift_JIS',
        })
        for (const label of [
            'EUC-JP',
            'ISO-2022-JP',
            'GBK',
            'gb18030',
            'Big5',
            'EUC-KR',
        ]) {
            const xml = Buffer.from(cii('x', '', label))
            // eslint-disable-next-line no-await-in-loop -- one reading per encoding
            const reading = await readXmlInvoice(xml)
            expect(reading).toEqual({
                status: 'unreadable',
                reason: 'encoding',
                message: `The encoding ${label} is not supported`,
                encoding: label,
            })
        }
    })

    test('is unreadable beyond the limits', async () => {
        const nested = cii(
            'x',
            `${'<a:X>'.repeat(100_000)}${'</a:X>'.repeat(100_000)}`,
        )
        expect(await readXmlInvoice(nested)).toEqual({
            status: 'unreadable',
            reason: 'limit',
            message: 'The elements are nested deeper than 64 levels',
            line: 4,
            // The root and 63 elements in it are 64 levels.
            column: 5 + 63 * 5,
        })
        expect(
            await readXmlInvoice(facturX, { limits: { maxInputBytes: 1024 } }),
        ).toEqual({
            status: 'unreadable',
            reason: 'limit',
            message: 'The XML is larger than 1024 bytes',
        })
        expect(
            await readXmlInvoice(text(facturX), {
                limits: { maxInputBytes: 1024 },
            }),
        ).toMatchObject({ status: 'unreadable', reason: 'limit' })
        expect(
            await readXmlInvoice(facturX, { limits: { maxElements: 10 } }),
        ).toMatchObject({
            status: 'unreadable',
            reason: 'limit',
            message: 'The document has more than 10 elements',
        })
        expect(
            await readXmlInvoice(facturX, { limits: { maxAttributes: 3 } }),
        ).toMatchObject({
            status: 'unreadable',
            reason: 'limit',
            message: 'The document has more than 3 attributes',
        })
        expect(
            (
                await readXmlInvoice(facturX, {
                    limits: {
                        maxInputBytes: facturX.byteLength,
                        maxDepth: Infinity,
                    },
                })
            ).status,
        ).toBe('ready')
    })

    test('with invalid limits is an error of the caller', async () => {
        for (const value of [-1, Number.NaN, '1'])
            // eslint-disable-next-line no-await-in-loop -- one call per value
            await expect(
                readXmlInvoice('<a/>', {
                    limits: { maxDepth: value as number },
                }),
            ).rejects.toThrow(
                new TypeError('limits.maxDepth must be a number of at least 0'),
            )
    })
})

test('a request given up while the reader loads reads no XML', async () => {
    const controller = new AbortController()
    const reason = new Error('left the document')
    controller.abort(reason)
    await expect(
        readXmlInvoiceFrom(undefined, '<a/>', {}, controller.signal),
    ).rejects.toBe(reason)
})
