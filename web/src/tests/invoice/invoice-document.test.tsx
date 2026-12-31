// `<InvoiceDocument>`: the whole invoice in both JSX runtimes, the place of
// the address in the window of an envelope, long invoices, the language and
// what applications can change.
import { afterAll, describe, expect, test } from 'bun:test'
import { createElement as react } from 'react'
import {
    createEngine,
    createInvoice,
    Document,
    type Invoice,
    InvoiceDocument,
    invoiceDocument,
    type InvoiceDocumentProps,
    type InvoiceInput,
    invoiceToXml,
    Page,
    renderToIrSync,
    Text,
} from '../../index.ts'
import type { PdfNode } from '../../jsx/Types/element.types.ts'
import * as React from '../../react.ts'
import { sameDocument } from '../../react/same-document.ts'
import { renderToPdfDetailed } from '../../react/render.ts'
import { openPdf } from '../../viewer/core.ts'
import { fixture } from '../fixtures.ts'
import { eInvoiceSamples } from '../standards/e-invoices.tsx'

const engine = await createEngine()
afterAll(() => engine.close())

const input: InvoiceInput = {
    number: 'RE-2026-0042',
    issueDate: '2026-12-01',
    dueDate: '2026-12-15',
    currency: 'EUR',
    seller: {
        name: 'Muster IT GmbH',
        address: {
            line1: 'Musterstraße 1',
            postalCode: '12345',
            city: 'Musterstadt',
            countryCode: 'DE',
        },
        vatId: 'DE123456789',
        contact: {
            name: 'Buchhaltung',
            telephone: '+49 30 12345678',
            email: 'rechnungen@muster-it.example.com',
        },
        electronicAddress: { id: 'rechnungen@example.com', scheme: 'EM' },
    },
    buyer: {
        name: 'Beispiel AG',
        address: {
            line1: 'Beispielweg 2',
            postalCode: '54321',
            city: 'Beispielstadt',
            countryCode: 'DE',
        },
        electronicAddress: { id: 'einkauf@example.com', scheme: 'EM' },
    },
    buyerReference: 'PO-2026-118',
    tax: 19,
    lines: [{ name: 'Wartung', quantity: 2, unit: 'hour', unitPrice: 85 }],
    payment: { iban: 'DE02120300000000202051' },
}
const invoice = createInvoice(input)

const mm = 72 / 25.4
/** A line of text on a page, in millimetres from its top left corner. */
interface Line {
    readonly text: string
    readonly left: number
    readonly right: number
    readonly top: number
    readonly bottom: number
}

/** The text of every page, as the viewer reads it from the PDF. */
async function pagesOf(props: InvoiceDocumentProps<PdfNode>) {
    const pdf = await openPdf(
        await engine.render(<InvoiceDocument {...props} />),
    )
    try {
        const pages: Line[][] = []
        for (let index = 0; index < pdf.pageCount; index++) {
            // eslint-disable-next-line no-await-in-loop -- Pages are read in order.
            const { text } = await pdf.getPageContent(index)
            pages.push(
                text.map(({ text: content, x, y, width, height }) => ({
                    text: content,
                    left: x / mm,
                    right: (x + width) / mm,
                    top: y / mm,
                    bottom: (y + height) / mm,
                })),
            )
        }
        return pages
    } finally {
        pdf.close()
    }
}

function textOf(lines: readonly Line[] | undefined): string {
    return (lines ?? []).map(({ text }) => text).join('\n')
}

/** The line that contains `text`, the only one on its page. */
function lineWith(lines: readonly Line[] | undefined, text: string): Line {
    const found = (lines ?? []).filter((line) => line.text.includes(text))
    expect(found).toHaveLength(1)
    return found[0]!
}

describe('the samples of the Standards workflow', () => {
    test.each(eInvoiceSamples('de'))(
        '$name: both JSX runtimes and the factory give the same PDF',
        async ({ invoice: sample }) => {
            const props = {
                invoice: sample,
                lang: 'de',
                intro: 'Guten Tag,\nwir berechnen Ihnen:',
                outro: 'Mit freundlichen Grüßen',
            }
            const [own, factory, fromReact] = await Promise.all([
                engine.renderDetailed(<InvoiceDocument {...props} />),
                engine.renderDetailed(invoiceDocument(props)),
                renderToPdfDetailed(react(React.InvoiceDocument, props), {
                    engine,
                }),
            ])
            expect(factory.pdf).toEqual(own.pdf)
            expect(fromReact.pdf).toEqual(own.pdf)
            expect(own.warnings).toEqual([])
            expect(fromReact.warnings).toEqual([])
        },
    )
})

describe('the first page', () => {
    test('has the address of the buyer in the window of an envelope', async () => {
        for (const letterhead of [undefined, fixture('pdf/letterhead.pdf')]) {
            // eslint-disable-next-line no-await-in-loop -- One after another.
            const [page] = await pagesOf({
                invoice: createInvoice({
                    ...input,
                    buyer: {
                        ...input.buyer,
                        address: { ...input.buyer.address, line2: 'Gebäude 7' },
                        contact: {
                            name: 'Einkauf',
                            telephone: '+49 40 123',
                            email: 'einkauf@example.com',
                        },
                    },
                }),
                letterhead,
            })
            const sender = 'Muster IT GmbH · Musterstraße 1 · 12345 Musterstadt'
            const address = [
                'Beispiel AG',
                'Einkauf',
                'Beispielweg 2',
                'Gebäude 7',
                '54321 Beispielstadt',
            ].map((text) => lineWith(page, text))
            const inWindow = page!.filter(
                ({ left, top }) => left < 110 && top > 45 && top < 90,
            )
            expect(textOf(inWindow)).toBe(
                [sender, ...address.map(({ text }) => text)].join('\n'),
            )
            for (const { left, right, bottom } of inWindow) {
                expect(left).toBeCloseTo(25, 0)
                expect(right).toBeLessThan(105)
                expect(bottom).toBeLessThan(90)
            }
            // 45 mm and the 17.7 mm above the address in DIN 5008.
            expect(address[0]!.top).toBeGreaterThan(62.7)
            expect(address[0]!.top).toBeLessThan(64)
            expect(textOf(page)).toContain(
                'Rechnung RE-2026-0042 · Seite 1 von 1',
            )
        }
    })

    test('keeps long values within the margins', async () => {
        const [page] = await pagesOf({
            invoice: createInvoice({
                ...input,
                buyerReference: 'X'.repeat(80),
                contractReference: 'Rahmenvertrag über Wartung und Pflege 2026',
                buyer: {
                    ...input.buyer,
                    name: 'Beispielgesellschaft für angewandte Datenverarbeitung und Beratung mbH',
                },
            }),
        })
        for (const { left, right } of page!) {
            expect(left).toBeGreaterThan(24.5)
            expect(right).toBeLessThan(190.5)
        }
    })

    test('has the data of the seller, unless the letterhead shows it', async () => {
        const [own] = await pagesOf({ invoice })
        expect(textOf(own).match(/Muster IT GmbH/gu)).toHaveLength(3)
        const [printed] = await pagesOf({
            invoice,
            letterhead: fixture('pdf/letterhead.pdf'),
        })
        // The line above the address stays, for the window.
        expect(textOf(printed).match(/Muster IT GmbH/gu)).toHaveLength(1)
        for (const page of [own, printed])
            expect(textOf(page)).toContain('DE123456789')
    })

    test('has a logo in the corner, unless there is a letterhead', () => {
        const logo =
            '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 3 1"><rect width="3" height="1"/></svg>'
        const letterhead = fixture('pdf/letterhead.pdf')
        const shown = JSON.stringify(
            renderToIrSync(<InvoiceDocument invoice={invoice} logo={logo} />),
        )
        expect(shown).toContain('"alt":"Muster IT GmbH"')
        const both = renderToIrSync(
            <InvoiceDocument
                invoice={invoice}
                logo={logo}
                letterhead={letterhead}
            />,
        )
        expect(both).toEqual(
            renderToIrSync(
                <InvoiceDocument invoice={invoice} letterhead={letterhead} />,
            ),
        )
    })
})

test('a long invoice repeats the header and keeps the totals together', async () => {
    const lines = Array.from({ length: 80 }, (_, index) => ({
        name: `Artikel ${index + 1}`,
        quantity: index + 1,
        unitPrice: 9.95,
    }))
    for (const letterhead of [undefined, fixture('pdf/letterhead.pdf')]) {
        const positions = new Set<number>()
        // Ends of the table at different heights, also right at the bottom.
        for (const count of [60, 62, 64, 66, 68, 70, 72, 74, 76, 78, 80]) {
            // eslint-disable-next-line no-await-in-loop -- One after another.
            const pages = await pagesOf({
                invoice: createInvoice({
                    ...input,
                    lines: lines.slice(0, count),
                }),
                letterhead,
            })
            expect(pages.length).toBeGreaterThan(2)
            for (const [index, page] of pages.entries()) {
                const text = textOf(page)
                expect(text).toContain(`Seite ${index + 1} von ${pages.length}`)
                if (text.includes('Artikel'))
                    expect(text.match(/Einzelpreis/gu)).toHaveLength(1)
            }
            const totals = pages.filter((page) =>
                /Positionssumme|Zahlbetrag/u.test(textOf(page)),
            )
            expect(totals).toHaveLength(1)
            expect(textOf(totals[0])).toMatch(
                /Positionssumme[^]*USt\. 19[^]*Zahlbetrag/u,
            )
            positions.add(Math.round(lineWith(totals[0], 'Zahlbetrag').top))
        }
        expect(positions.size).toBeGreaterThan(5)
    }
})

/** The language and the title of the document for a buyer in `countryCode`. */
function metaFor(countryCode: string, lang?: string) {
    const { buyer } = input
    const address = { ...buyer.address, countryCode }
    const { meta } = renderToIrSync(
        <InvoiceDocument
            invoice={createInvoice({ ...input, buyer: { ...buyer, address } })}
            lang={lang}
        />,
    )
    return meta
}

describe('the language', () => {
    test.each<[string, string | undefined, string, string]>([
        ['DE', undefined, 'de', 'Rechnung RE-2026-0042'],
        ['AT', undefined, 'de', 'Rechnung RE-2026-0042'],
        ['FR', undefined, 'en', 'Invoice RE-2026-0042'],
        ['FR', 'de-DE', 'de-DE', 'Rechnung RE-2026-0042'],
        ['DE', 'en-GB', 'en-GB', 'Invoice RE-2026-0042'],
    ])(
        'for a buyer in %s with lang %p is %s',
        (country, lang, shown, title) => {
            expect(metaFor(country, lang)).toMatchObject({ lang: shown, title })
        },
    )
})

describe('what an application changes', () => {
    test('classes come after the ones of the package', () => {
        const ir = JSON.stringify(
            renderToIrSync(
                <InvoiceDocument
                    invoice={invoice}
                    className="pt-[50mm] font-serif"
                    classNames={{
                        title: 'text-teal-700',
                        lines: 'mt-4',
                        header: 'bg-teal-700 text-white',
                        totals: 'w-[60mm]',
                    }}
                />,
            ),
        )
        for (const classes of [
            /"pr-\[20mm\][^"]*pt-\[15mm\][^"]*pt-\[50mm\] font-serif"/u,
            /"[^"]*font-bold text-teal-700"/u,
            /"[^"]*text-\[9pt\] mt-4"/u,
            /"font-bold bg-teal-700 text-white"/u,
            /"[^"]*w-\[85mm\] w-\[60mm\]"/u,
        ])
            expect(ir).toMatch(classes)
    })

    test('the text before and after the lines can have elements', async () => {
        const [page] = await pagesOf({
            invoice,
            intro: [<Text>Guten Tag,</Text>, <Text>vielen Dank.</Text>],
            outro: <Text className="font-bold">Bis bald</Text>,
        })
        const [intro, table, terms, outro] = [
            'vielen Dank.',
            'Wartung',
            'Fällig am',
            'Bis bald',
        ].map((text) => lineWith(page, text).top)
        expect([intro, table, terms, outro]).toEqual(
            [intro!, table!, terms!, outro!].toSorted((a, b) => a - b),
        )
    })

    test('a text that is left out leaves no gap', () => {
        const empty = renderToIrSync(<InvoiceDocument invoice={invoice} />)
        for (const none of [undefined, null, false, ''])
            expect(
                renderToIrSync(
                    <InvoiceDocument
                        invoice={invoice}
                        title={undefined}
                        intro={none}
                        outro={none}
                    />,
                ),
            ).toEqual(empty)
        const text = JSON.stringify(
            renderToIrSync(<InvoiceDocument invoice={invoice} intro={2026} />),
        )
        expect(text).toContain('"2026"')
    })

    test('the same input is the same document for a preview', () => {
        const [first, second, other] = [85, 85, 90].map((unitPrice) => (
            <InvoiceDocument
                invoice={createInvoice({
                    ...input,
                    lines: [{ name: 'Wartung', quantity: 2, unitPrice }],
                })}
            />
        ))
        expect(sameDocument(first, second)).toBe(true)
        expect(sameDocument(first, other)).toBe(false)
    })

    test('the document takes its own properties', () => {
        const document = renderToIrSync(
            <InvoiceDocument
                invoice={invoice}
                profile="XRECHNUNG"
                title="December"
                author="Accounts"
                standard="pdf-a-3u"
                attachments={[
                    {
                        name: 'hours.csv',
                        src: 'day,hours',
                        mimeType: 'text/csv',
                        relationship: 'Supplement',
                    },
                ]}
            />,
        )
        expect(document).toMatchObject({
            meta: { title: 'December', author: 'Accounts' },
            standards: ['pdf-a-3u'],
            facturX: { conformanceLevel: 'XRECHNUNG' },
        })
        expect(document.attachments?.map(({ name }) => name)).toEqual([
            'hours.csv',
            'xrechnung.xml',
        ])
    })

    test('an unknown property gives a warning', async () => {
        const props = { invoice, letterHead: 'x' }
        const { warnings } = await engine.renderDetailed(
            <InvoiceDocument {...props} />,
        )
        expect(warnings).toEqual([
            expect.objectContaining({
                code: 'UNKNOWN_PROPERTY',
                message: expect.stringContaining(
                    '<InvoiceDocument>',
                ) as unknown,
                suggestion: 'letterhead',
            }),
        ])
    })

    test('needs an invoice from createInvoice()', async () => {
        for (const wrong of [undefined, null, input]) {
            const props = { invoice: wrong as unknown as Invoice }
            const expected = {
                code: 'INVOICE_INVALID',
                path: 'invoice',
            }
            expect(() =>
                renderToIrSync(<InvoiceDocument {...props} />),
            ).toThrow(expect.objectContaining(expected))
            // eslint-disable-next-line no-await-in-loop -- One after another.
            await expect(
                renderToPdfDetailed(react(React.InvoiceDocument, props), {
                    engine,
                }),
            ).rejects.toMatchObject(expected)
        }
    })
})

/** A page of one line with an e-invoice. */
function pageWith(eInvoice: Parameters<typeof Document>[0]['eInvoice']) {
    return renderToIrSync(
        <Document eInvoice={eInvoice}>
            <Page>
                <Text>Page</Text>
            </Page>
        </Document>,
    )
}

describe('eInvoice', () => {
    test('takes the invoice itself, with the profile EN 16931', () => {
        const short = pageWith(invoice)
        expect(short).toEqual(pageWith({ invoice }))
        expect(short).toEqual(pageWith({ invoice, profile: 'EN 16931' }))
        expect(short.facturX).toMatchObject({ conformanceLevel: 'EN 16931' })
        expect(short.attachments?.[0]).toMatchObject({
            src: invoiceToXml(invoice, { format: 'factur-x' }),
        })
        expect(
            pageWith({ invoice, profile: 'XRECHNUNG' }).facturX,
        ).toMatchObject({ conformanceLevel: 'XRECHNUNG' })
    })

    test('names a value that is no invoice', () => {
        for (const wrong of [null, {}, { invoice: {} }, input])
            expect(() => pageWith(wrong as unknown as Invoice)).toThrow(
                expect.objectContaining({
                    code: 'INVOICE_INVALID',
                    path: 'eInvoice.invoice',
                }),
            )
    })
})
