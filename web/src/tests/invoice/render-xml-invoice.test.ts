// The PDF view of invoice XML (#378): every value that the viewer's invoice
// tab shows reaches the document, the first page names the original file
// with its SHA-256 hash, and the PDF carries no electronic invoice. The
// committed IR of the views in xml-invoice-views.ts feeds the visual suite
// (core/tests/visual.rs), which rasterizes them with hayro.
import { describe, expect, test } from 'bun:test'
import { createHash } from 'node:crypto'
import { readFileSync } from 'node:fs'
import {
    getInvoiceFile,
    invoiceToXml,
    type InvoiceXmlFormat,
    readXmlInvoice,
    renderToIr,
    renderXmlInvoice,
    RentnerPdfError,
    type XmlInvoice,
    type XmlInvoiceAmount,
    type XmlInvoiceValue,
} from '../../index.ts'
import { invoiceLabels } from '../../invoice/labels.ts'
import { sha256, sha256Hex } from '../../invoice/sha256.ts'
import { xmlInvoiceDocument } from '../../invoice/xml-invoice-document.ts'
import { codeName, xmlInvoiceText } from '../../invoice/xml-invoice-text.ts'
import { corpusWire } from '../corpus/wire.ts'
import { fixture, pageCount, pdfText } from '../fixtures.ts'
import { manyLinesInvoice } from '../react/Components/InvoiceView/many-lines.ts'
import { settle } from '../settle.ts'
import { eInvoiceSamples } from '../standards/e-invoices.tsx'
import { xmlInvoiceViewDocument, xmlInvoiceViews } from './xml-invoice-views.ts'

const utf8 = new TextEncoder()
function hashOf(bytes: Uint8Array) {
    return createHash('sha256').update(bytes).digest('hex')
}

async function invoiceOf(xml: Uint8Array): Promise<XmlInvoice> {
    const reading = await readXmlInvoice(xml)
    if (reading.status !== 'ready') throw new Error(JSON.stringify(reading))
    return reading.invoice
}

/** Every string of the document's IR: texts, table cells and metadata. */
async function shownText(
    invoice: XmlInvoice,
    locale: 'en' | 'de',
): Promise<string> {
    const ir = await renderToIr(
        xmlInvoiceDocument(invoice, { fileName: 'x.xml', sha256: '' }, locale),
    )
    const strings: string[] = []
    JSON.stringify(ir, (_, value: unknown) => {
        if (typeof value === 'string') strings.push(value)
        return value
    })
    return strings.join('\n')
}

function isValue(node: object): node is XmlInvoiceValue {
    return typeof (node as { readonly text?: unknown }).text === 'string'
}

/**
 * The values that the invoice tab of the viewer shows (#370), with their
 * key: every value of the model but the tax scheme ('VAT'), the format code
 * of CII dates, the currency of an amount (its money format shows it), the
 * allowance indicator, an embedded attachment and a base quantity of one.
 */
function shownValues(
    node: unknown,
    key = '',
    found: [string, XmlInvoiceValue][] = [],
): [string, XmlInvoiceValue][] {
    if (Array.isArray(node)) {
        for (const item of node) shownValues(item, key, found)
        return found
    }
    if (typeof node !== 'object' || node === null) return found
    const value = isValue(node) ? node : undefined
    if (key === 'baseQuantity' && Number(value?.value) === 1) return found
    if (value !== undefined && value.value !== '' && key !== 'attachment')
        found.push([key, value])
    for (const [name, child] of Object.entries(node)) {
        const hidden =
            name === 'format' ||
            name === 'chargeIndicator' ||
            (name === 'scheme' && key === 'tax') ||
            (name === 'currency' && value !== undefined)
        if (!hidden) shownValues(child, name, found)
    }
    return found
}

/**
 * The texts that may show `value`: as it is or formatted as a number,
 * percentage, amount, date or account in the document language. A VAT
 * category shows as its name.
 */
function candidates(
    invoice: XmlInvoice,
    locale: 'en' | 'de',
    key: string,
    value: XmlInvoiceValue,
): string[] {
    const labels = invoiceLabels(locale)
    const category = codeName(labels.taxCategories, value.value)
    if (key === 'category' && category !== undefined) return [category]
    const text = xmlInvoiceText(locale, labels, invoice.currency?.value)
    return [
        value.value,
        text.decimal(value),
        text.rate(value),
        // In its own currency, or in the invoice currency without one.
        text.money(value as XmlInvoiceAmount),
        text.date(value),
        text.account(value),
    ].filter((candidate) => candidate !== undefined)
}

/**
 * The values of `invoice` that the document does not show. The VAT category
 * S shows as its rate, and a zero rate of another category as the name of
 * the category, as the invoice components show them.
 */
async function missingValues(
    invoice: XmlInvoice,
    locale: 'en' | 'de',
): Promise<string[]> {
    const shown = await shownText(invoice, locale)
    const taxes = new Set<unknown>()
    function collect(node: unknown): void {
        if (Array.isArray(node)) node.forEach(collect)
        else if (typeof node === 'object' && node !== null) {
            for (const [name, child] of Object.entries(node)) {
                if (name === 'tax' && child !== undefined) taxes.add(child)
                collect(child)
            }
        }
    }
    collect(invoice)
    const implied = new Set<XmlInvoiceValue>()
    for (const tax of taxes as Set<{
        category?: XmlInvoiceValue
        rate?: XmlInvoiceValue
    }>) {
        if (tax.category?.value === 'S' && tax.rate !== undefined)
            implied.add(tax.category)
        if (tax.category?.value !== 'S' && Number(tax.rate?.value) === 0)
            if (tax.rate !== undefined) implied.add(tax.rate)
    }
    return shownValues(invoice)
        .filter(([, value]) => !implied.has(value))
        .filter(
            ([key, value]) =>
                !candidates(invoice, locale, key, value).some((candidate) =>
                    shown.includes(candidate),
                ),
        )
        .map(([key, value]) => `${key} ${value.path}: ${value.value}`)
}

const formats: readonly InvoiceXmlFormat[] = [
    'factur-x',
    'xrechnung-cii',
    'xrechnung-ubl',
]

const samples = eInvoiceSamples().flatMap(({ name, invoice }) =>
    formats.map((format) => ({
        name: `${name} ${format}`,
        xml: utf8.encode(invoiceToXml(invoice, { format })),
    })),
)

const creditNotes = [
    ['CII', fixture('e-invoices/all-fields-credit-note.cii.xml')],
    ['UBL', fixture('e-invoices/all-fields-credit-note.ubl.xml')],
] as const

/** A PDF carries no invoice XML and no Factur-X, ZUGFeRD or XRechnung metadata. */
async function expectNoElectronicInvoice(pdf: Uint8Array): Promise<void> {
    expect(await getInvoiceFile(pdf)).toBeUndefined()
    const text = pdfText(pdf)
    for (const marker of [
        '/EmbeddedFiles',
        '/AF',
        '/AFRelationship',
        'fx:',
        'factur-x',
        'Factur-X',
        'ZUGFeRD',
        'xrechnung.xml',
        'urn:factur-x',
        'pdfaid:',
    ]) {
        expect(text).not.toContain(marker)
    }
}

describe('renderXmlInvoice', () => {
    test.each(samples)(
        'renders the Standards sample $name without an electronic invoice',
        async ({ xml }) => {
            const pdf = await renderXmlInvoice(xml, {
                fileName: 'invoice.xml',
            })
            expect(pdfText(pdf).startsWith('%PDF-')).toBe(true)
            expect(pageCount(pdf)).toBeGreaterThan(0)
            await expectNoElectronicInvoice(pdf)
        },
    )

    test.each(samples)(
        'shows every value of the Standards sample $name',
        async ({ xml }) => {
            const invoice = await invoiceOf(xml)
            expect(await missingValues(invoice, 'en')).toEqual([])
            expect(await missingValues(invoice, 'de')).toEqual([])
        },
    )

    test.each(creditNotes)(
        'shows every value of the %s credit note with all fields',
        async (_, xml) => {
            const invoice = await invoiceOf(xml)
            expect(await missingValues(invoice, 'en')).toEqual([])
            expect(await missingValues(invoice, 'de')).toEqual([])
        },
    )

    test.each(creditNotes)(
        'titles the %s credit note and labels it in English and German',
        async (_, xml) => {
            const invoice = await invoiceOf(xml)
            const english = await shownText(invoice, 'en')
            const german = await shownText(invoice, 'de')
            expect(english).toContain('Credit note CN-2026-0099')
            expect(english).toContain('Amount due')
            expect(english).toContain('Dec 18, 2026')
            expect(english).toContain('€256.11')
            expect(english).toContain('VAT 19% on €190.00')
            expect(german).toContain('Gutschrift CN-2026-0099')
            expect(german).toContain('Zahlbetrag')
            expect(german).toContain('Verkäufer')
            expect(german).toContain('Steuerbevollmächtigter des Verkäufers')
            expect(german).toContain('18.12.2026')
            expect(german).toContain('256,11\u00a0€')
            expect(german).toContain('USt. 19\u00a0% auf 190,00\u00a0€')
            const pdf = await renderXmlInvoice(xml, {
                fileName: 'credit-note.xml',
                locale: 'de',
            })
            expect(pageCount(pdf)).toBeGreaterThan(1)
            await expectNoElectronicInvoice(pdf)
        },
    )

    test('names units and countries beside their codes', async () => {
        const invoice = await invoiceOf(
            fixture('e-invoices/all-fields-credit-note.cii.xml'),
        )
        const english = await shownText(invoice, 'en')
        const german = await shownText(invoice, 'de')
        for (const text of ['2 units (C62)', '1 hour (HUR)', 'Germany (DE)'])
            expect(english.split('\n')).toContain(text)
        for (const text of [
            '2 Einheiten (C62)',
            '1 Stunde (HUR)',
            'Deutschland (DE)',
        ])
            expect(german.split('\n')).toContain(text)
    })

    test('puts many line items on several pages with the footer on each', async () => {
        const xml = utf8.encode(manyLinesInvoice(500))
        const invoice = await invoiceOf(xml)
        expect(await missingValues(invoice, 'en')).toEqual([])
        const pdf = await renderXmlInvoice(xml, { fileName: 'many-lines.xml' })
        const pages = pageCount(pdf)
        expect(pages).toBeGreaterThan(10)
        const ir = await renderToIr(
            xmlInvoiceDocument(
                invoice,
                { fileName: 'many-lines.xml', sha256: hashOf(xml) },
                'en',
            ),
        )
        expect(JSON.stringify(ir.pages[0]?.footer)).toContain(
            'View of the electronic invoice many-lines.xml',
        )
        await expectNoElectronicInvoice(pdf)
    })

    test('names the original file and its SHA-256 hash on the first page', async () => {
        const xml = fixture('zugferd/factur-x.xml')
        const invoice = await invoiceOf(xml)
        const ir = await renderToIr(
            xmlInvoiceDocument(
                invoice,
                { fileName: 'factur-x.xml', sha256: hashOf(xml) },
                'de',
            ),
        )
        const [title, notice] = ir.pages[0]?.children ?? []
        expect(JSON.stringify(title)).toContain('Rechnung RE-2026-0042')
        const marking = JSON.stringify(notice)
        expect(marking).toContain(
            'Die Originalrechnung ist die unten genannte XML-Datei',
        )
        expect(marking).toContain('factur-x.xml')
        expect(marking).toContain(hashOf(xml))
        expect(ir.attachments).toBeUndefined()
        expect(ir.facturX).toBeUndefined()
        expect(ir.standards).toBeUndefined()
    })

    test('hashes the bytes of the file, and a string as UTF-8', async () => {
        const bytes = fixture('e-invoices/all-fields-credit-note.ubl.xml')
        const xml = new TextDecoder().decode(bytes)
        expect(await sha256Hex(bytes)).toBe(hashOf(bytes))
        expect(await sha256Hex(utf8.encode(xml))).toBe(hashOf(utf8.encode(xml)))
        // Each render of the same XML is the same document.
        const [fromBytes, fromText] = await Promise.all([
            renderXmlInvoice(bytes, { fileName: 'a.xml' }),
            renderXmlInvoice(xml, { fileName: 'a.xml' }),
        ])
        expect(pdfText(fromBytes)).toContain('/Title')
        expect(pageCount(fromBytes)).toBe(pageCount(fromText))
    })

    test('hashes without crypto.subtle like the platform', () => {
        const cases = [
            new Uint8Array(0),
            utf8.encode('abc'),
            utf8.encode(
                'abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq',
            ),
            ...[55, 56, 63, 64, 65, 119, 120, 1000].map((length) =>
                Uint8Array.from({ length }, (_, index) => (index * 31) % 256),
            ),
            fixture('e-invoices/all-fields-credit-note.cii.xml'),
        ]
        for (const bytes of cases) {
            expect(Buffer.from(sha256(bytes)).toString('hex')).toBe(
                hashOf(bytes),
            )
        }
        expect(Buffer.from(sha256(utf8.encode('abc'))).toString('hex')).toBe(
            'ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad',
        )
    })

    test('rejects XML of another kind as unsupported', async () => {
        const error = await settle(
            renderXmlInvoice('<Order xmlns="urn:example"/>', {
                fileName: 'order.xml',
            }),
        )
        expect(error).toBeInstanceOf(RentnerPdfError)
        expect(error).toMatchObject({
            code: 'INVOICE_INVALID',
            details: { status: 'unsupported' },
        })
        expect((error as Error).message).toContain('order.xml')
    })

    test.each([
        ['syntax', '<rsm:CrossIndustryInvoice>', { line: '1' }],
        ['doctype', '<!DOCTYPE a [<!ENTITY b "c">]><a>&b;</a>', {}],
        [
            'encoding',
            '<?xml version="1.0" encoding="x-unknown"?><CrossIndustryInvoice xmlns="urn:un:unece:uncefact:data:standard:CrossIndustryInvoice:100"/>',
            { encoding: 'x-unknown' },
        ],
    ] as const)(
        'rejects unreadable XML with the reason %s',
        async (reason, xml, details) => {
            // As bytes: a string is decoded already, whatever it declares.
            const error = await settle(
                renderXmlInvoice(utf8.encode(xml), { fileName: 'broken.xml' }),
            )
            expect(error).toBeInstanceOf(RentnerPdfError)
            expect(error).toMatchObject({
                code: 'INVOICE_INVALID',
                details: { status: 'unreadable', reason, ...details },
            })
            expect((error as Error).message).toStartWith(
                `broken.xml is unreadable (${reason}`,
            )
        },
    )

    test('rejects XML beyond the limits of the reader', async () => {
        const error = await settle(
            renderXmlInvoice(fixture('zugferd/factur-x.xml'), {
                fileName: 'large.xml',
                limits: { maxInputBytes: 100 },
            }),
        )
        expect(error).toMatchObject({
            code: 'INVOICE_INVALID',
            details: { status: 'unreadable', reason: 'limit' },
        })
    })

    test('checks its options and the signal', async () => {
        const xml = fixture('zugferd/factur-x.xml')
        expect(
            await settle(
                renderXmlInvoice(xml, {
                    fileName: ' ',
                }),
            ),
        ).toBeInstanceOf(TypeError)
        expect(
            await settle(
                renderXmlInvoice(xml, {
                    fileName: 'a.xml',
                    // @ts-expect-error -- English and German only
                    locale: 'fr',
                }),
            ),
        ).toBeInstanceOf(TypeError)
        expect(
            await settle(
                renderXmlInvoice(xml, {
                    fileName: 'a.xml',
                    signal: AbortSignal.abort(),
                }),
            ),
        ).toMatchObject({ code: 'ABORTED' })
    })

    test('renders with the engine of the options', async () => {
        const inputs: unknown[] = []
        const pdf = await renderXmlInvoice(fixture('zugferd/factur-x.xml'), {
            fileName: 'factur-x.xml',
            engine: {
                render: (input) => {
                    inputs.push(input)
                    return Promise.resolve(new Uint8Array([1]))
                },
            },
        })
        expect([...pdf]).toEqual([1])
        expect(inputs).toHaveLength(1)
    })
})

function committed(file: string): unknown {
    return JSON.parse(
        readFileSync(
            new URL(
                `../../../../fixtures/invoice-views/${file}`,
                import.meta.url,
            ),
            'utf8',
        ),
    )
}

describe('the PDF views of the visual suite', () => {
    test.each(xmlInvoiceViews)(
        '$name matches fixtures/invoice-views (otherwise run `bun run fixtures:generate`)',
        async (view) => {
            const wire = await corpusWire(
                view.name,
                await xmlInvoiceViewDocument(view),
            )
            expect(wire.ir).toEqual(committed(`${view.name}.json`))
            // eslint-disable-next-line @typescript-eslint/no-unnecessary-type-arguments -- without it, `expect` infers the asset paths and rejects the committed list
            expect<unknown>(wire.assets).toEqual(
                committed(`${view.name}.assets.json`),
            )
            for (const [path, bytes] of wire.channel) {
                expect(Buffer.compare(fixture(path), bytes)).toBe(0)
            }
        },
    )
})
