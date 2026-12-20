import { describe, expect, test } from 'bun:test'
import {
    type Invoice,
    type InvoicePartyInput,
    invoiceToXml,
    type InvoiceXmlFormat,
    readXmlInvoice,
    type XmlInvoice,
    type XmlInvoiceValue,
} from '../../index.ts'
import type { XmlElement } from '../../invoice/Types/xml-reader.ts'
import { readXml } from '../../invoice/xml-reader.ts'
import { fixture } from '../fixtures.ts'
import { eInvoiceSamples } from '../standards/e-invoices.tsx'

function invoiceOf(xml: string | Uint8Array): XmlInvoice {
    const reading = readXmlInvoice(xml)
    if (reading.status !== 'ready') throw new Error(JSON.stringify(reading))
    return reading.invoice
}

const text = (bytes: Uint8Array) => new TextDecoder().decode(bytes)

const isValue = (node: object): node is XmlInvoiceValue =>
    typeof (node as { readonly text?: unknown }).text === 'string'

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
const unescape = (written: string) =>
    written.replace(/&(\w+);/g, (_, name: string) => references[name] ?? '')
const escape = (name: string) => name.replace(/[.-]/g, '\\$&')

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

/**
 * The paths of the elements without element children and of the
 * attributes besides namespace declarations.
 */
function leavesOf(
    element: XmlElement,
    parent = '',
    found: string[] = [],
): readonly string[] {
    const path = `${parent}/${element.name}[${element.index}]`
    for (const { name } of element.attributes)
        if (name !== 'xmlns' && !name.startsWith('xmlns:'))
            found.push(`${path}/@${name}`)
    if (element.children.length === 0) found.push(path)
    for (const child of element.children) leavesOf(child, path, found)
    return found
}

const limits = {
    maxInputBytes: Infinity,
    maxDepth: 64,
    maxElements: Infinity,
    maxAttributes: Infinity,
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
    const record = (field: string, defined: boolean) =>
        fields.set(field, (fields.get(field) ?? false) || defined)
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
const party = (input: Partial<InvoicePartyInput>) => ({
    name: input.name,
    vatId: input.vatId,
    ids: input.id === undefined ? [] : [input.id],
    legalRegistrationId: input.legalRegistrationId,
    electronicAddress: input.electronicAddress?.id,
    address: input.address,
    contact: input.contact,
})

const tax = ({
    category,
    rate,
    exemptionReason,
}: Invoice['lines'][0]['tax']) => ({
    category,
    rate,
    exemptionReason,
})

/** The values of the model without what differs between the syntaxes. */
const comparable = (invoice: XmlInvoice): Record<string, unknown> =>
    JSON.parse(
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

describe('the invoice data of the XML', () => {
    test('has the values of the Factur-X fixture where the XML has them', () => {
        const invoice = invoiceOf(facturX)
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

    test('has what the invoices of the package contain', () => {
        for (const { invoice } of eInvoiceSamples())
            for (const format of formats) {
                const xml = invoiceToXml(invoice, { format })
                const read = invoiceOf(xml)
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
                        typeCode: credit ? '381' : '380',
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
                                : { date: invoice.deliveryDate },
                        payment: {
                            means: [
                                {
                                    typeCode: invoice.payment?.meansCode,
                                    creditTransfer: {
                                        accountId: invoice.payment?.iban,
                                    },
                                },
                            ],
                        },
                        allowances: invoice.allowances.map((allowance) => ({
                            chargeIndicator: 'false',
                            amount: allowance.amount,
                            reason: allowance.reason,
                            tax: tax(allowance.tax),
                        })),
                        charges: [],
                        taxBreakdown: invoice.taxBreakdown.map((subtotal) => ({
                            tax: tax(subtotal.tax),
                            taxableAmount: subtotal.taxableAmount,
                            taxAmount: subtotal.taxAmount,
                        })),
                        totals: {
                            ...invoice.totals,
                            // The XML leaves out an allowance total without allowances.
                            allowanceTotal:
                                invoice.allowances.length === 0
                                    ? undefined
                                    : invoice.totals.allowanceTotal,
                        },
                        lines: invoice.lines.map((line) => ({
                            id: line.id,
                            quantity: line.quantity,
                            netAmount: line.netAmount,
                            price: { netPrice: line.unitPrice },
                            // Exemption reasons are only in the VAT breakdown.
                            tax: {
                                category: line.tax.category,
                                rate: line.tax.rate,
                            },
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
        const cases = [
            ['cii', 'e-invoices/all-fields-credit-note.cii.xml'],
            ['ubl', 'e-invoices/all-fields-credit-note.ubl.xml'],
        ] as const
        const read = Object.fromEntries(
            cases.map(([syntax, path]) => {
                const bytes = fixture(path)
                return [syntax, { xml: text(bytes), invoice: invoiceOf(bytes) }]
            }),
        ) as Record<
            (typeof cases)[number][0],
            { xml: string; invoice: XmlInvoice }
        >

        test.each(cases)('%s gives each field a value', (syntax) => {
            const fields = fieldsOf(read[syntax].invoice, 'invoice', new Map())
            const absent = [...fields]
                .filter(([, defined]) => !defined)
                .map(([field]) => field)
                .toSorted()
            // UBL has neither subject codes of notes nor formats of dates.
            expect(absent).toEqual(
                syntax === 'ubl' ? ['notes.subjectCode', 'value.format'] : [],
            )
        })

        test.each(cases)('%s reads every element and attribute', (syntax) => {
            const { xml, invoice } = read[syntax]
            const located = new Set(
                valuesOf(invoice).map(([, { path }]) => path),
            )
            const unread = new Set(
                leavesOf(readXml(xml, limits))
                    .filter((path) => !located.has(path))
                    .map((path) => path.replace(/\[\d+\]/g, '')),
            )
            // Codes that choose the field of a value, and data that EN 16931 does not have.
            expect([...unread]).toEqual(
                syntax === 'cii'
                    ? [
                          '/rsm:CrossIndustryInvoice/rsm:SupplyChainTradeTransaction/ram:IncludedSupplyChainTradeLineItem/ram:SpecifiedLineTradeAgreement/ram:GrossPriceProductTradePrice/ram:AppliedTradeAllowanceCharge/ram:ChargeIndicator/udt:Indicator',
                          '/rsm:CrossIndustryInvoice/rsm:SupplyChainTradeTransaction/ram:IncludedSupplyChainTradeLineItem/ram:SpecifiedLineTradeSettlement/ram:AdditionalReferencedDocument/ram:TypeCode',
                          '/rsm:CrossIndustryInvoice/rsm:SupplyChainTradeTransaction/ram:ApplicableHeaderTradeAgreement/ram:SellerTradeParty/ram:SpecifiedTaxRegistration/ram:ID/@schemeID',
                          '/rsm:CrossIndustryInvoice/rsm:SupplyChainTradeTransaction/ram:ApplicableHeaderTradeAgreement/ram:BuyerTradeParty/ram:SpecifiedTaxRegistration/ram:ID/@schemeID',
                          '/rsm:CrossIndustryInvoice/rsm:SupplyChainTradeTransaction/ram:ApplicableHeaderTradeAgreement/ram:SellerTaxRepresentativeTradeParty/ram:SpecifiedTaxRegistration/ram:ID/@schemeID',
                          '/rsm:CrossIndustryInvoice/rsm:SupplyChainTradeTransaction/ram:ApplicableHeaderTradeAgreement/ram:AdditionalReferencedDocument/ram:TypeCode',
                          '/rsm:CrossIndustryInvoice/rsm:SupplyChainTradeTransaction/ram:ApplicableHeaderTradeAgreement/ram:SpecifiedProcuringProject/ram:Name',
                      ]
                    : [
                          '/CreditNote/cac:AdditionalDocumentReference/cbc:DocumentTypeCode',
                          '/CreditNote/cac:AccountingSupplierParty/cac:Party/cac:PartyIdentification/cbc:ID/@schemeID',
                          '/CreditNote/cac:AccountingSupplierParty/cac:Party/cac:PartyTaxScheme/cac:TaxScheme/cbc:ID',
                          '/CreditNote/cac:AccountingCustomerParty/cac:Party/cac:PartyTaxScheme/cac:TaxScheme/cbc:ID',
                          '/CreditNote/cac:TaxRepresentativeParty/cac:PartyTaxScheme/cac:TaxScheme/cbc:ID',
                          '/CreditNote/cac:PaymentMeans/cac:CardAccount/cbc:NetworkID',
                          '/CreditNote/cac:CreditNoteLine/cac:DocumentReference/cbc:DocumentTypeCode',
                          '/CreditNote/cac:CreditNoteLine/cac:Price/cac:AllowanceCharge/cbc:ChargeIndicator',
                      ],
            )
            expectLocated(xml, invoice)
        })

        test('are the same in CII and UBL', () => {
            const cii = comparable(read.cii.invoice)
            const ubl = comparable(read.ubl.invoice)
            // BT-8 uses the code lists of each syntax: 29 and 35 for the date of the invoice.
            expect(read.cii.invoice.taxPointDateCode?.value).toBe('29')
            expect(read.ubl.invoice.taxPointDateCode?.value).toBe('35')
            expect(ubl).toEqual({
                ...cii,
                taxPointDateCode: ubl['taxPointDateCode'],
            })
        })
    })
})

const cii = (profile: string, body: string, encoding = 'UTF-8') =>
    `<?xml version="1.0" encoding="${encoding}"?>
<CrossIndustryInvoice xmlns="urn:un:unece:uncefact:data:standard:CrossIndustryInvoice:100" xmlns:a="urn:un:unece:uncefact:data:standard:ReusableAggregateBusinessInformationEntity:100">
    <ExchangedDocumentContext><a:GuidelineSpecifiedDocumentContextParameter><a:ID>${profile}</a:ID></a:GuidelineSpecifiedDocumentContextParameter></ExchangedDocumentContext>
    ${body}
</CrossIndustryInvoice>`

describe('the invoice data of CII', () => {
    test('names the profile by its identifier', () => {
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
        ] as const) {
            const invoice = invoiceOf(cii(identifier, ''))
            expect([identifier, invoice.profile]).toEqual([identifier, profile])
            expect(invoice.specificationId?.value).toBe(identifier)
        }
    })

    test('keeps the prefixes of the XML in paths and empty elements as values', () => {
        const invoice = invoiceOf(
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

    test('takes the VAT in the currency of the invoice and leaves out what is absent', () => {
        const invoice = invoiceOf(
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

    test('reads other encodings than UTF-8', () => {
        const body =
            '<ExchangedDocument><a:ID>Käufer 1</a:ID></ExchangedDocument>'
        const utf16 = `\uFEFF${cii('x', body, 'UTF-16')}`
        for (const bytes of [
            Buffer.from(cii('x', body, 'ISO-8859-1'), 'latin1'),
            Buffer.from(utf16, 'utf16le'),
            Buffer.from(utf16, 'utf16le').swap16(),
            Buffer.from(`\uFEFF${cii('x', body)}`),
        ])
            expect(invoiceOf(bytes).number?.value).toBe('Käufer 1')
        expect(invoiceOf(`\uFEFF${cii('x', body)}`).number?.value).toBe(
            'Käufer 1',
        )
    })
})

test('a UBL invoice without content has no values', () => {
    const invoice = invoiceOf(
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

test('XML of another kind is unsupported', () => {
    for (const xml of [
        '<rsm:CrossIndustryDocument xmlns:rsm="urn:ferd:CrossIndustryDocument:invoice:1p0"/>',
        '<rsm:SCRDMCCBDACIOMessageStructure xmlns:rsm="urn:un:unece:uncefact:data:SCRDMCCBDACIOMessageStructure:100"/>',
        '<Order xmlns="urn:oasis:names:specification:ubl:schema:xsd:Order-2"/>',
        '<CreditNote xmlns="urn:oasis:names:specification:ubl:schema:xsd:Invoice-2"/>',
        '<CrossIndustryInvoice/>',
        '<Invoice/>',
    ])
        expect(readXmlInvoice(xml)).toEqual({ status: 'unsupported' })
})

describe('XML that the reader refuses', () => {
    test('is unreadable with the reason and position', () => {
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
            expect(readXmlInvoice(xml)).toEqual({
                status: 'unreadable',
                ...expected,
            })
    })

    test('is unreadable beyond the limits', () => {
        const nested = cii(
            'x',
            `${'<a:X>'.repeat(100_000)}${'</a:X>'.repeat(100_000)}`,
        )
        expect(readXmlInvoice(nested)).toEqual({
            status: 'unreadable',
            reason: 'limit',
            message: 'The elements are nested deeper than 64 levels',
            line: 4,
            // The root and 63 elements in it are 64 levels.
            column: 5 + 63 * 5,
        })
        expect(
            readXmlInvoice(facturX, { limits: { maxInputBytes: 1024 } }),
        ).toEqual({
            status: 'unreadable',
            reason: 'limit',
            message: 'The XML is larger than 1024 bytes',
        })
        expect(
            readXmlInvoice(text(facturX), { limits: { maxInputBytes: 1024 } }),
        ).toMatchObject({ status: 'unreadable', reason: 'limit' })
        expect(
            readXmlInvoice(facturX, { limits: { maxElements: 10 } }),
        ).toMatchObject({
            status: 'unreadable',
            reason: 'limit',
            message: 'The document has more than 10 elements',
        })
        expect(
            readXmlInvoice(facturX, { limits: { maxAttributes: 3 } }),
        ).toMatchObject({
            status: 'unreadable',
            reason: 'limit',
            message: 'The document has more than 3 attributes',
        })
        expect(
            readXmlInvoice(facturX, {
                limits: {
                    maxInputBytes: facturX.byteLength,
                    maxDepth: Infinity,
                },
            }).status,
        ).toBe('ready')
    })

    test('with invalid limits is an error of the caller', () => {
        for (const value of [-1, Number.NaN, '1'])
            expect(() =>
                readXmlInvoice('<a/>', {
                    limits: { maxDepth: value as number },
                }),
            ).toThrow(
                new TypeError('limits.maxDepth must be a number of at least 0'),
            )
    })
})
