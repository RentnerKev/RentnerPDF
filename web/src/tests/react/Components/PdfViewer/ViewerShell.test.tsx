/** @jsxImportSource react */
import { expect, test } from 'bun:test'
import * as React from 'react'
import {
    invoiceWasmEngine,
    readWithin,
} from '../../../../invoice/wasm-invoice-reader.ts'
import { invoiceReader } from '../../../../viewer/internal-document.ts'
import type {
    ViewerInvoiceReader,
    ViewerLayoutWriter,
} from '../../../../viewer/Types/document.types.ts'
import type {
    PdfAnnotation,
    PdfFileOptions,
    PdfFormField,
    PdfFormValues,
} from '../../../../viewer/core.ts'
import type {
    ViewerDocumentState,
    ViewerShellProps,
} from '../../../../react/Components/PdfViewer/Types/viewer.types.ts'
import { annotationTools } from '../../../../react/Components/PdfViewer/viewer-annotation-tools.ts'
import { ViewerInvoice } from '../../../../react/Components/PdfViewer/Components/ViewerInvoice.tsx'
import { viewerGerman } from '../../../../react/Components/PdfViewer/viewer-german.ts'
import { ViewerShell } from '../../../../react/Components/PdfViewer/Components/ViewerShell.tsx'
import { enter, fire, type HostElement } from '../../client-root.ts'
import { withPageDocument } from '../../page-document.ts'
import {
    box,
    byTag,
    byText,
    contents,
    emptyPage,
    fakeDocument,
    partOf,
    pick,
    ready,
    size,
    tools,
    withViewer,
} from './viewer-screen.tsx'
import { fixture } from '../../../fixtures.ts'
import { germanPage, runsOf } from '../InvoiceView/invoice-pages.ts'

// React exposes act() in its development build.
const clientTest = test.skipIf(process.env.NODE_ENV === 'production')

const control = { ctrlKey: true }
function isDisabled(element: HostElement) {
    return element.getAttribute('disabled') !== undefined
}
clientTest(
    'shows the pages near the viewport with their text and safe links',
    async () => {
        const document = fakeDocument()
        await withViewer(
            ready(document),
            async ({ all, get, errors, viewport }) => {
                // The second page starts below the window.
                expect(document.rendered).toEqual(['visible 1'])
                expect(all('Page 2')).toEqual([])
                expect(get('Page 1').frames).toEqual([size])
                expect(get('Page 1').getAttribute('aria-hidden')).toBe('false')

                const [layer] = viewport.findAll(
                    (element) => element.getAttribute('data-text-layer') === '',
                )
                expect(layer?.children.map((run) => run.textContent)).toEqual([
                    'Invoice 42',
                    'see invoice 41',
                ])
                // The browser's own text is 100 px wide, the one in the PDF 80.
                expect(layer?.children[0]?.style.transform).toBe(
                    'rotate(0deg) scaleX(0.8)',
                )
                expect(layer?.children[1]?.style.transform).toStartWith(
                    'rotate(90deg)',
                )

                expect(
                    byTag(viewport, 'A').map((link) =>
                        link.getAttribute('href'),
                    ),
                ).toEqual(['https://example.test/terms', '#page=3'])
                expect(errors).toEqual([])
            },
        )
    },
)

clientTest(
    'moves through the pages with keys, buttons, links and the page field',
    async () => {
        const viewer = ready(fakeDocument())
        await withViewer(viewer, async ({ get, click, press, viewport }) => {
            function page() {
                return get('Page number').value
            }
            expect(page()).toBe('1')
            expect(isDisabled(get('Previous page'))).toBe(true)

            const next = await press('PageDown')
            expect(next.defaultPrevented).toBe(true)
            expect(page()).toBe('2')
            expect(viewport.scrollTop).toBe(820)
            expect(isDisabled(get('Previous page'))).toBe(false)

            await click('Next page')
            expect(page()).toBe('3')
            expect(isDisabled(get('Next page'))).toBe(true)
            await press('Home')
            expect(page()).toBe('1')
            expect(viewport.scrollTop).toBe(0)

            // The link leads to a place inside the page.
            const jump = await click('Go to page 3')
            expect(jump.defaultPrevented).toBe(true)
            expect(page()).toBe('3')
            expect(viewport.scrollTop).toBe(1640 + 300)

            viewport.scrollTop = 830
            await fire(viewport, 'scroll')
            expect(page()).toBe('2')

            const field = get('Page number')
            await enter(field, '99')
            expect(page()).toBe('99')
            await fire(field, 'keydown', { key: 'Enter' })
            expect(page()).toBe('3')
            await enter(field, 'one')
            await fire(field, 'keydown', { key: 'Escape' })
            expect(page()).toBe('3')
            // An input method confirms its text with Enter, too.
            const { scrollTop } = viewport
            await enter(field, '1')
            await fire(field, 'keydown', { key: 'Enter', isComposing: true })
            expect(page()).toBe('1')
            expect(viewport.scrollTop).toBe(scrollTop)
        })
    },
)

clientTest(
    'highlights a match and comments on pages with the keyboard',
    async () => {
        const files: PdfFileOptions[] = []
        const document = fakeDocument({
            getPdfBlob: async (options = {}) => {
                files.push(options)
                return new Blob(['%PDF-'])
            },
        })
        const changes: (readonly PdfAnnotation[])[] = []
        function notes() {
            return changes
                .at(-1)
                ?.map((item) => `${item.type} ${item.pageIndex + 1}`)
        }
        await withViewer(
            ready(document),
            async ({ all, get, click, press, until, viewport, errors }) => {
                // Without any text to mark, the panel says what to do.
                await press('h')
                await until(() =>
                    all('Highlights and comments').some((list) =>
                        list.parentNode?.textContent.includes('Select text'),
                    ),
                )
                expect(changes).toEqual([])

                await press('PageDown')
                await press('c')
                await until(() => all('Comment on page 2').length === 1)
                await enter(get('Comment on page 2'), 'Who pays?')
                const marker = get('Comment: Who pays?')
                await fire(marker, 'keydown', { key: 'ArrowDown' })
                expect(changes.at(-1)).toEqual([
                    {
                        type: 'comment',
                        pageIndex: 1,
                        x: 12,
                        y: 16,
                        text: 'Who pays?',
                    },
                ])

                await press('f', control)
                await enter(get('Find in document'), 'invoice 42')
                await until(() => viewport.textContent.includes('Invoice 42'))
                await until(() =>
                    viewport
                        .findAll(({ tagName }) => tagName === 'MARK')
                        .some(
                            (mark) =>
                                mark.getAttribute('data-current') !== null,
                        ),
                )
                await press('h')
                await until(() => notes()?.length === 2)
                expect(notes()).toEqual(['highlight 1', 'comment 2'])
                expect(changes.at(-1)![0]).toEqual({
                    type: 'highlight',
                    pageIndex: 0,
                    boxes: [box],
                    text: 'Invoice 42',
                })

                await withPageDocument(async ({ downloads }) => {
                    await click('Download PDF')
                    await until(() => downloads.length === 1)
                })
                expect(files[0]?.annotations).toEqual([...changes.at(-1)!])

                // The list leads to the page of the comment.
                const item = byText(viewport.parentNode!, 'Comment, page 2')
                await fire(item, 'click')
                await until(() => all('Comment: Who pays?').length === 1)
                await fire(get('Comment: Who pays?'), 'keydown', {
                    key: 'Delete',
                })
                expect(viewport.ownerDocument.activeElement).toBe(viewport)
                await click('Remove highlight on page 1')
                expect(notes()).toEqual([])
                expect(errors).toEqual([])
            },
            {
                tools: { ...tools, annotations: annotationTools },
                onAnnotationsChange: (annotations) =>
                    void changes.push(annotations),
            },
        )
    },
)

clientTest('has no comments for encrypted PDFs', async () => {
    await withViewer(
        ready(fakeDocument({ isEncrypted: true })),
        async ({ all, press, viewport }) => {
            await press('c')
            await press('b')
            expect(all('Highlights and comments')).toEqual([])
            expect(viewport.textContent).not.toContain('Comment')
        },
        { tools: { ...tools, annotations: annotationTools } },
    )
})

function labels(root: HostElement) {
    return byTag(root, 'BUTTON').map(({ textContent }) => textContent)
}
const invoiceTools = { ...tools, Invoice: ViewerInvoice }
function invoiceFile(xml: string | Uint8Array) {
    return {
        name: 'ZUGFeRD/invoice.xml',
        xml: new Blob([typeof xml === 'string' ? xml : new Uint8Array(xml)]),
    }
}

/** The labels and values of each entry of a list of the invoice view. */
function fieldRows(list: HostElement) {
    return list.children.map((row) =>
        row.children.map(({ textContent }) => textContent),
    )
}
function headings(panel: HostElement) {
    return byTag(panel, 'H3').map(({ textContent }) => textContent)
}
/** The style elements that the invoice tab brings. */
function invoiceStyles(root: HostElement) {
    return byTag(root, 'STYLE').filter(({ textContent }) =>
        textContent.includes('invoicePanel'),
    )
}
/** The verdict of the validation section, once its code has loaded. */
function verdictOf(panel: HostElement) {
    return panel.findAll(
        (element) =>
            element.getAttribute('data-pdf-part') === 'invoiceValidationStatus',
    )[0]
}
/** Whether the tab has validated the invoice. */
function validated(panel: HostElement) {
    return () =>
        !['validating', undefined].includes(
            verdictOf(panel)?.getAttribute('data-verdict'),
        )
}
/** The totals: the last table of an invoice without notes. */
function totals(panel: HostElement) {
    return Object.fromEntries(
        byTag(byTag(panel, 'TABLE').at(-1)!, 'TR').map((row) =>
            row.children.map(({ textContent }) => textContent),
        ),
    )
}

clientTest('shows the invoice data of the PDF and saves its XML', async () => {
    const xml = fixture('zugferd/factur-x.xml')
    const document = fakeDocument({
        getInvoiceFile: async () => invoiceFile(xml),
    })
    await withViewer(
        ready(document),
        async ({ get, until, viewport, errors }) => {
            const panel = get('Invoice data')
            await until(validated(panel))
            expect(panel.getAttribute('data-pdf-part')).toBe('invoicePanel')
            expect(headings(panel)).toEqual([
                'Comparison with the pages',
                'Validation',
                'Document',
                'Parties',
                'Delivery',
                'References',
                'Line items (2)',
                'VAT breakdown',
                'Totals',
                'Payment',
            ])
            expect(fieldRows(byTag(panel, 'DL')[0]!)).toEqual([
                ['Invoice number', 'RE-2026-0042'],
                ['Document type', 'Invoice (380)'],
                ['Issue date', 'Dec 1, 2026'],
                ['Currency', 'Euro (EUR)'],
                ['Profile', 'EN 16931'],
                ['Syntax', 'Cross Industry Invoice (CII)'],
            ])
            expect(verdictOf(panel)?.textContent).toBe(
                'Valid: no errors or warnings.',
            )
            expect(fieldRows(byTag(panel, 'DL')[1]!)).toEqual([
                ['Name', 'Muster IT GmbH'],
                [
                    'Address',
                    'Musterstraße 1',
                    '12345 Musterstadt',
                    'Germany (DE)',
                ],
                ['VAT ID', 'DE123456789'],
            ])
            expect(totals(panel)).toEqual({
                'Sum of line net amounts': '€705.00',
                'Total without VAT': '€705.00',
                VAT: '€133.95',
                'Total with VAT': '€838.95',
                'Amount due': '€838.95',
            })
            // The PDF is already there.
            expect(footerLabels(viewport.parentNode!)).toEqual(['Download XML'])
            await withPageDocument(async ({ downloads }) => {
                await fire(
                    byText(viewport.parentNode!, 'Download XML'),
                    'click',
                )
                expect(downloads[0]?.name).toBe('ZUGFeRD_invoice.xml')
                expect(await downloads[0]!.file).toEqual(xml)
                // The report of the validation is named after the PDF.
                await fire(byText(panel, 'Download report'), 'click')
                await until(() => downloads.length === 2)
                expect(downloads[1]?.name).toBe('RE-2026-0042-validation.json')
                expect(
                    JSON.parse(
                        new TextDecoder().decode(await downloads[1]!.file),
                    ),
                ).toMatchObject({
                    // The name as the PDF has it.
                    file: { name: 'ZUGFeRD/invoice.xml', size: xml.byteLength },
                    status: 'valid',
                    profile: 'EN 16931',
                })
            })
            expect(errors).toEqual([])
        },
        {
            tools: invoiceTools,
            sidebar: 'invoice',
            source: '/invoices/RE-2026-0042.pdf?download=1',
        },
    )
})

clientTest('shows the invoice data of a UBL credit note', async () => {
    const document = fakeDocument({
        getInvoiceFile: async () =>
            invoiceFile(fixture('e-invoices/all-fields-credit-note.ubl.xml')),
    })
    await withViewer(
        ready(document),
        async ({ get, until, errors }) => {
            const panel = get('Invoice data')
            await until(validated(panel))
            expect(headings(panel)).toEqual([
                'Comparison with the pages',
                'Validation',
                'Document',
                'Parties',
                'Delivery',
                'References',
                'Line items (2)',
                'Allowances and charges',
                'VAT breakdown',
                'Totals',
                'Payment',
                'Notes',
            ])
            expect(
                Object.fromEntries(fieldRows(byTag(panel, 'DL')[0]!)),
            ).toMatchObject({
                'Invoice number': 'CN-2026-0099',
                'Document type': 'Credit note (381)',
                'Issue date': 'Dec 18, 2026',
                Profile: 'XRECHNUNG',
                Syntax: 'UBL credit note',
            })
            expect(verdictOf(panel)?.textContent).toBe(
                'Invalid: 3 errors, 1 warning.',
            )
            expect(
                byTag(panel, 'H4').map(({ textContent }) => textContent),
            ).toContain('Payee')
            expect(errors).toEqual([])
        },
        { tools: invoiceTools, sidebar: 'invoice' },
    )
})

/** The marks on the pages. */
function pageMarks(viewport: HostElement) {
    return viewport.findAll((element) =>
        (element.getAttribute('data-pdf-part') ?? '')
            .split(' ')
            .includes('mark'),
    )
}

clientTest(
    'marks the values of the invoice on the pages and goes to them',
    async () => {
        const pages = [germanPage.slice(0, 10), germanPage.slice(10), []]
        const document = fakeDocument({
            getInvoiceFile: async () =>
                invoiceFile(fixture('zugferd/factur-x.xml')),
            getPageContent: async (index) => ({
                ...emptyPage,
                text: runsOf(pages[index] ?? []),
            }),
        })
        const changes: (readonly PdfAnnotation[])[] = []
        await withViewer(
            ready(document),
            async ({ get, click, until, update, viewport, errors }) => {
                const panel = get('Invoice data')
                await until(() => panel.textContent.includes('15 matching'))
                await until(() => pageMarks(viewport).length > 0)
                // The first page shows the parties, the number and the date.
                expect(pageMarks(viewport)).toHaveLength(4)
                await click('Amount due on page 2')
                // The amount stands on the third line of the second page.
                expect(viewport.scrollTop).toBe(820 + 50 + 2 * 14)
                await click('Invoice number on page 1')
                expect(viewport.scrollTop).toBe(50 + 4 * 14)
                // The marks are no highlights of the reader.
                expect(changes).toEqual([])
                await update({ sidebar: false })
                await until(() => pageMarks(viewport).length === 0)
                expect(errors).toEqual([])
            },
            {
                tools: { ...invoiceTools, annotations: annotationTools },
                sidebar: 'invoice',
                onAnnotationsChange: (annotations) =>
                    void changes.push(annotations),
            },
        )
    },
)

clientTest('brings the styles of the invoice tab with the nonce', async () => {
    const document = fakeDocument({
        getInvoiceFile: async () =>
            invoiceFile(fixture('zugferd/factur-x.xml')),
    })
    await withViewer(
        ready(document),
        async ({ get, update, viewport }) => {
            const root = viewport.parentNode!.parentNode!
            const styles = invoiceStyles(root)
            expect(styles).toHaveLength(1)
            expect(styles[0]?.getAttribute('nonce')).toBe('n0nce')
            // Only the tab brings them.
            expect(
                byTag(root, 'STYLE').filter(({ textContent }) =>
                    textContent.includes('invoiceTable'),
                ),
            ).toEqual(styles)
            expect(get('Invoice data').parentNode?.tagName).toBe('ASIDE')
            await update({ unstyled: true })
            expect(invoiceStyles(root)).toEqual([])
        },
        { tools: invoiceTools, sidebar: 'invoice', nonce: 'n0nce' },
    )
})

clientTest('says why there is no invoice data to show', async () => {
    const failure = new Error('too large')
    const cases = [
        [undefined, 'contains no invoice data', false],
        ['', 'is damaged', false],
        ['<Invoice>', 'is damaged', true],
        // The reader refuses the multi-byte encodings of Chinese, Japanese and Korean.
        [
            '<?xml version="1.0" encoding="Shift_JIS"?><Invoice/>',
            'The invoice data uses the encoding Shift_JIS, which is not supported.',
            true,
        ],
        // Bytes invalid in a supported encoding are damaged.
        [Buffer.from('<Invoice>\xE4</Invoice>', 'latin1'), 'is damaged', true],
        ['<Invoice/>', 'cannot show this kind', true],
        [failure, 'Could not read', false],
    ] as const
    for (const [content, message, hasFile] of cases) {
        const reading = Promise.withResolvers<void>()
        const document = fakeDocument({
            getInvoiceFile: async () => {
                await reading.promise
                if (content instanceof Error) throw content
                return content === undefined ? undefined : invoiceFile(content)
            },
        })
        // eslint-disable-next-line no-await-in-loop -- One viewer after another.
        await withViewer(
            ready(document),
            async ({ get, until, errors }) => {
                const panel = get('Invoice data')
                expect(panel.textContent).toBe('Reading the invoice data…')
                reading.resolve()
                await until(() => panel.textContent.includes(message))
                expect(labels(panel.parentNode!).includes('Download XML')).toBe(
                    hasFile,
                )
                expect(errors).toEqual(
                    content instanceof Error ? [failure] : [],
                )
            },
            { tools: invoiceTools, sidebar: 'invoice' },
        )
    }
})

clientTest(
    'names other type codes and the currency of each amount',
    async () => {
        const xml = `<rsm:CrossIndustryInvoice xmlns:rsm="urn:un:unece:uncefact:data:standard:CrossIndustryInvoice:100" xmlns:ram="urn:un:unece:uncefact:data:standard:ReusableAggregateBusinessInformationEntity:100">
<rsm:ExchangedDocument><ram:TypeCode>constructor</ram:TypeCode></rsm:ExchangedDocument>
<rsm:SupplyChainTradeTransaction><ram:ApplicableHeaderTradeSettlement><ram:InvoiceCurrencyCode>CHF</ram:InvoiceCurrencyCode>
<ram:SpecifiedTradeSettlementHeaderMonetarySummation><ram:TaxBasisTotalAmount>50.00</ram:TaxBasisTotalAmount><ram:TaxTotalAmount currencyID="EUR">8.50</ram:TaxTotalAmount></ram:SpecifiedTradeSettlementHeaderMonetarySummation>
</ram:ApplicableHeaderTradeSettlement></rsm:SupplyChainTradeTransaction></rsm:CrossIndustryInvoice>`
        const document = fakeDocument({
            getInvoiceFile: async () => invoiceFile(xml),
        })
        await withViewer(
            ready(document),
            async ({ get, until, errors }) => {
                const panel = get('Invoice data')
                await until(() => byTag(panel, 'H3').length > 0)
                expect(
                    Object.fromEntries(fieldRows(byTag(panel, 'DL')[0]!)),
                ).toMatchObject({
                    'Document type': 'constructor',
                    Currency: 'Swiss Franc (CHF)',
                })
                expect(totals(panel)).toEqual({
                    'Total without VAT': 'CHF\u00a050.00',
                    VAT: '€8.50',
                })
                expect(errors).toEqual([])
            },
            { tools: invoiceTools, sidebar: 'invoice' },
        )
    },
)

clientTest('keeps the XML to save when the invoice reader fails', async () => {
    const failure = new Error('no reader')
    // A file whose bytes the reader cannot get, as when its module fails to load.
    const xml = new (class extends Blob {
        override arrayBuffer(): Promise<ArrayBuffer> {
            return Promise.reject(failure)
        }
    })(['<Invoice/>'])
    const document = fakeDocument({
        getInvoiceFile: async () => ({ name: 'invoice.xml', xml }),
    })
    await withViewer(
        ready(document),
        async ({ get, until, errors }) => {
            const panel = get('Invoice data')
            await until(() => panel.textContent.includes('Could not read'))
            expect(labels(panel.parentNode!).includes('Download XML')).toBe(
                true,
            )
            expect(errors).toEqual([failure])
        },
        { tools: invoiceTools, sidebar: 'invoice' },
    )
})

clientTest('offers the XML to save while the invoice is read', async () => {
    const bytes = Promise.withResolvers<ArrayBuffer>()
    // Bytes that arrive late stand in for a reader that loads slowly.
    const xml = new (class extends Blob {
        override arrayBuffer(): Promise<ArrayBuffer> {
            return bytes.promise
        }
    })(['<Invoice/>'])
    const document = fakeDocument({
        getInvoiceFile: async () => ({ name: 'invoice.xml', xml }),
    })
    await withViewer(
        ready(document),
        async ({ get, until, errors }) => {
            const panel = get('Invoice data')
            await until(() =>
                labels(panel.parentNode!).includes('Download XML'),
            )
            expect(panel.textContent).toBe('Reading the invoice data…')
            bytes.resolve(await new Blob(['<Invoice/>']).arrayBuffer())
            await until(() =>
                panel.textContent.includes('cannot show this kind'),
            )
            expect(errors).toEqual([])
        },
        { tools: invoiceTools, sidebar: 'invoice' },
    )
})

/**
 * A reader in place of a worker, for a copy of the reader that no page
 * compiles, as under a policy without 'wasm-unsafe-eval'. It records what
 * it was asked to do with which XML.
 */
function workerReader() {
    const engine = invoiceWasmEngine(
        new URL(
            '../../../../wasm/pkg/rentnerpdf_invoice.wasm',
            import.meta.url,
        ),
    )
    const asked: (readonly ['read' | 'validate', Uint8Array | string])[] = []
    const reader: ViewerInvoiceReader = {
        wasm: new URL('data:application/wasm;base64,AA=='),
        read: async (input, limits, { validate = false } = {}) => {
            asked.push([validate ? 'validate' : 'read', input])
            const { read, validate: check } = await engine
            return readWithin(validate ? check : read, input, limits)
        },
    }
    return { reader, asked }
}

clientTest(
    'reads the invoice in the worker where the page cannot',
    async () => {
        const xml = fixture('zugferd/factur-x.xml')
        const { reader, asked } = workerReader()
        const document = {
            ...fakeDocument({ getInvoiceFile: async () => invoiceFile(xml) }),
            [invoiceReader]: reader,
        }
        await withViewer(
            ready(document),
            async ({ get, until, errors }) => {
                const panel = get('Invoice data')
                await until(validated(panel))
                expect(panel.textContent).toContain('RE-2026-0042')
                expect(labels(panel.parentNode!)).toContain('Download XML')
                // The worker validates the XML as well.
                expect(verdictOf(panel)?.textContent).toBe(
                    'Valid: no errors or warnings.',
                )
                expect(asked).toEqual([
                    ['read', new Uint8Array(xml)],
                    ['validate', new Uint8Array(xml)],
                ])
                expect(errors).toEqual([])
            },
            { tools: invoiceTools, sidebar: 'invoice' },
        )
    },
)

clientTest(
    'offers the invoice data only when the app asks for it',
    async () => {
        const viewer = ready(fakeDocument())
        await withViewer(
            viewer,
            async ({ press, update, viewport, all }) => {
                const root = viewport.parentNode!
                await press('b')
                expect(labels(root)).toContain('Outline')
                expect(labels(root)).not.toContain('Invoice')
                await update({ toolbar: { invoice: true } })
                await fire(byText(root, 'Invoice'), 'click')
                expect(all('Invoice data')).toHaveLength(1)
                await update({ toolbar: true })
                expect(all('Invoice data')).toEqual([])
            },
            { tools: invoiceTools },
        )
    },
)

clientTest('keeps its keys away from text fields', async () => {
    await withViewer(ready(fakeDocument()), async ({ get, press }) => {
        const field = get('Page number')
        await fire(field, 'keydown', { key: 'End' })
        await fire(field, 'keydown', { key: '-' })
        expect(field.value).toBe('1')
        expect(get('Zoom level').textContent).toBe('100%')

        await press('End', { altKey: true })
        await press('x')
        expect(field.value).toBe('1')
        await press('End')
        expect(field.value).toBe('3')
    })
})

async function resize(viewport: HostElement, width: number) {
    viewport.clientWidth = width
    await React.act(async () => {
        EventTarget.prototype.dispatchEvent.call(
            globalThis,
            new Event('resize'),
        )
    })
}

clientTest('fits the window until a zoom is chosen', async () => {
    const viewer = ready(fakeDocument())
    await withViewer(viewer, async ({ get, click, press, until, viewport }) => {
        function zoom() {
            return Number.parseInt(get('Zoom level').textContent, 10)
        }
        expect(zoom()).toBe(100)
        await resize(viewport, 340)
        expect(zoom()).toBe(50)
        // The pages shrink at once and are painted again after a pause.
        await until(() => get('Page 1').frames.at(-1)?.width === 300)

        await click('Zoom in')
        const chosen = zoom()
        expect(chosen).toBeGreaterThan(50)
        await resize(viewport, 800)
        expect(zoom()).toBe(chosen)
        await press('-')
        expect(zoom()).toBeLessThan(chosen)
    })
})

clientTest('fits the page width beyond 100% with page-width', async () => {
    await withViewer(
        ready(fakeDocument()),
        async ({ get, press, viewport }) => {
            function zoom() {
                return get('Zoom level').textContent
            }
            function sheet() {
                return get('Page 1').parentNode!.parentNode!.style
            }
            // 800 pixels less the inset on both sides.
            expect(zoom()).toBe('127%')
            expect(sheet().width).toBe('760px')
            await resize(viewport, 2_000)
            expect(zoom()).toBe('327%')
            await resize(viewport, 5_000)
            expect(zoom()).toBe('400%')

            await press('-')
            expect(zoom()).toBe('300%')
            await resize(viewport, 800)
            expect(zoom()).toBe('300%')
        },
        { initialScale: 'page-width' },
    )
})

clientTest('turns the pages and places them side by side', async () => {
    const viewer = ready(fakeDocument())
    await withViewer(viewer, async ({ get, press }) => {
        function turned(page: number) {
            return get(`Page ${page}`).parentNode!
        }
        function sheet(page: number) {
            return turned(page).parentNode!.style
        }
        await press('PageDown')
        expect(sheet(2)).toMatchObject({ width: '600px', height: '800px' })

        await press('r')
        expect(sheet(2)).toMatchObject({ width: '760px', height: '570px' })
        expect(turned(2).style.transform).toEndWith('rotate(90deg)')
        expect(get('Page number').value).toBe('2')
        await press('r')
        await press('r')
        await press('r')
        expect(sheet(2)).toMatchObject({ width: '600px', height: '800px' })

        await pick(get('Page layout'), 'Two-page spread')
        expect(sheet(2).top).toBe(sheet(1).top)
        expect(get('Page number').value).toBe('2')
    })
})

clientTest('finds text on all pages and walks through it', async () => {
    await withViewer(ready(fakeDocument()), async (screen) => {
        const { all, get, click, press, until, viewport } = screen
        const open = await press('f', control)
        expect(open.defaultPrevented).toBe(true)
        const field = get('Find in document')
        expect(field.ownerDocument.activeElement).toBe(field)
        function status() {
            return get('PDF search').findAll(
                (element) => element.getAttribute('role') === 'status',
            )[0]?.textContent
        }
        function marks() {
            return byTag(viewport, 'MARK').map((mark) => [
                mark.textContent,
                mark.getAttribute('data-current') === 'true',
            ])
        }

        await enter(field, 'INVOICE')
        expect(status()).toBe('Searching…')
        await until(() => status() === '1 of 3')
        expect(marks()).toEqual([
            ['Invoice', true],
            ['invoice', false],
        ])
        await fire(field, 'keydown', { key: 'Enter' })
        expect(status()).toBe('2 of 3')
        expect(marks()).toEqual([
            ['Invoice', false],
            ['invoice', true],
        ])
        await press('F3')
        expect(status()).toBe('3 of 3')
        expect(get('Page number').value).toBe('3')
        await click('Next match')
        expect(status()).toBe('1 of 3')
        await fire(field, 'keydown', { key: 'Enter', shiftKey: true })
        expect(status()).toBe('3 of 3')

        await enter(field, 'receipt')
        await until(() => status() === 'No matches')
        expect(isDisabled(get('Next match'))).toBe(true)

        await press('Escape')
        expect(all('PDF search')).toEqual([])
        expect(viewport.ownerDocument.activeElement).toBe(viewport)
    })
})

clientTest('searches the pages that can be read', async () => {
    const viewer = ready(
        fakeDocument({
            getPageContent: async (index) => {
                if (index === 1) throw new Error('Page 2 is damaged')
                return contents[index] ?? emptyPage
            },
        }),
    )
    await withViewer(viewer, async ({ get, click, until, errors }) => {
        await click('Search PDF')
        await enter(get('Find in document'), 'invoice')
        const search = get('PDF search')
        await until(() => search.textContent.includes('1 of 3 (partial)'))
        expect(errors).toContainEqual(new Error('Page 2 is damaged'))
    })
})

clientTest('opens pages from the thumbnails and the outline', async () => {
    const document = fakeDocument()
    await withViewer(
        ready(document),
        async ({ all, get, click, press, until, viewport }) => {
            const thumbnails = byTag(get('Page thumbnails'), 'BUTTON')
            await until(() => document.rendered.includes('background 3'))
            const third = thumbnails[2]!
            // The longer side of a thumbnail has 100 px.
            expect(byTag(third, 'CANVAS')[0]?.frames).toEqual([
                { width: 75, height: 100 },
            ])
            await fire(third, 'click')
            expect(get('Page number').value).toBe('3')
            expect(third.getAttribute('aria-current')).toBe('page')

            await fire(byText(get('Sidebar view'), 'Outline'), 'click')
            const entries = get('PDF outline')
            expect(entries.textContent).toBe('TermsNotes')
            await click('Expand Terms')
            expect(entries.textContent).toBe('TermsPaymentNotes')
            await fire(byText(entries, 'Terms'), 'click')
            expect(viewport.scrollTop).toBe(820 + 120)
            await click('Collapse Terms')
            expect(entries.textContent).toBe('TermsNotes')

            // The sidebar opens again where it was.
            await press('b')
            expect(all('PDF sidebar')).toEqual([])
            await press('b')
            expect(all('PDF outline')).toHaveLength(1)
        },
        { sidebar: 'thumbnails' },
    )
})

clientTest('says why the outline is empty', async () => {
    const missing = fakeDocument({ getOutline: async () => [] })
    const broken = fakeDocument({
        getOutline: async () => {
            throw new Error('Damaged outline')
        },
    })
    await withViewer(
        ready(missing),
        async ({ get, update, errors }) => {
            function message() {
                return get('PDF outline').textContent
            }
            expect(message()).toBe('This PDF has no outline.')
            await update({ document: ready(broken) })
            expect(message()).toBe('Could not load the outline.')
            expect(errors).toEqual([new Error('Damaged outline')])
        },
        { sidebar: 'outline' },
    )
})

function formField(
    name: string,
    properties: Partial<PdfFormField> = {},
): PdfFormField {
    return {
        ...box,
        name,
        type: 'text',
        value: '',
        ...properties,
    }
}

clientTest('collects the changed values of a form', async () => {
    const options = [
        { label: 'Germany', value: 'DE' },
        { label: 'Austria', value: 'AT' },
    ]
    const fields = [
        formField('name', { label: 'Full name', required: true }),
        formField('notes', { multiline: true }),
        formField('paid', { type: 'checkbox', value: 'On', exportValue: 'On' }),
        formField('card', { type: 'radio', exportValue: 'A', label: 'Card A' }),
        formField('card', { type: 'radio', exportValue: 'B', label: 'Card B' }),
        formField('country', { type: 'select', value: 'FR', options }),
        formField('city', { type: 'select', editable: true, options }),
        formField('stops', {
            type: 'select',
            list: true,
            multiple: true,
            value: 'DE',
            options,
        }),
        formField('sealed', { readOnly: true, value: 'fixed' }),
        formField('secret', { password: true }),
    ]
    const document = fakeDocument({
        pageCount: 1,
        getPageContent: async () => ({ ...emptyPage, fields }),
    })
    const changes: PdfFormValues[] = []
    await withViewer(
        ready(document),
        async ({ get, click }) => {
            expect(get('Full name').getAttribute('aria-required')).toBe('true')
            await enter(get('Full name'), 'Ada')
            expect(changes.at(-1)).toEqual({ name: 'Ada' })
            expect(get('Full name').value).toBe('Ada')

            expect(get('notes').tagName).toBe('TEXTAREA')
            await enter(get('notes'), 'Two\nlines')
            expect(get('paid').checked).toBe(true)
            await click('paid')
            expect(get('paid').checked).toBe(false)
            await click('Card B')
            expect(get('Card A').checked).toBe(false)
            expect(get('Card B').checked).toBe(true)
            // A value outside of the list stays a choice of its own.
            expect(
                get('country').options.map((option) => option.textContent),
            ).toEqual(['FR', 'Germany', 'Austria'])
            await enter(get('country'), 'AT')
            await enter(get('city'), 'Graz')
            expect(changes.at(-1)).toEqual({
                name: 'Ada',
                notes: 'Two\nlines',
                paid: '',
                card: 'B',
                country: 'AT',
                city: 'Graz',
            })

            // Several choices of a list are one value with a line for each.
            const stops = get('stops')
            const [germany, austria] = stops.options
            expect(stops.selectedOptions).toEqual([germany!])
            austria!.selected = true
            await fire(stops, 'change')
            expect(changes.at(-1)).toMatchObject({ stops: 'DE\nAT' })
            expect(stops.selectedOptions).toEqual([germany!, austria!])
            germany!.selected = false
            austria!.selected = false
            await fire(stops, 'change')
            expect(changes.at(-1)).toMatchObject({ stops: '' })

            expect(get('secret').type).toBe('password')
            expect(get('secret').getAttribute('autoComplete')).toBe(
                'new-password',
            )
            await enter(get('secret'), 'pass phrase')
            expect(changes.at(-1)).toMatchObject({ secret: 'pass phrase' })
            // The password in the file is unknown, so an empty one replaces it.
            await enter(get('secret'), '')
            expect(changes.at(-1)).toMatchObject({ secret: '' })

            // The value of the file is no change.
            await enter(get('Full name'), '')
            expect(changes.at(-1)).not.toHaveProperty('name')

            const count = changes.length
            expect(isDisabled(get('sealed'))).toBe(true)
            expect(isDisabled(get('secret'))).toBe(false)
            await enter(get('sealed'), 'open')
            expect(changes).toHaveLength(count)
        },
        { onFormChange: (values) => void changes.push(values) },
    )
})

clientTest('fills the screen and returns', async () => {
    await withViewer(
        ready(fakeDocument()),
        async ({ all, get, click, press }) => {
            const viewer = get('PDF viewer')
            const { ownerDocument } = viewer
            await press('f')
            expect(ownerDocument.fullscreenElement).toBe(viewer)
            expect(viewer.style.maxWidth).toBe('none')
            expect(all('Enter fullscreen')).toEqual([])
            await click('Exit fullscreen')
            expect(ownerDocument.fullscreenElement).toBeNull()
            expect(all('Enter fullscreen')).toHaveLength(1)
        },
    )
})

clientTest('a page that cannot be painted says so', async () => {
    const viewer = ready(
        fakeDocument({
            pageCount: 1,
            renderPage: async () => {
                throw new Error('Damaged page')
            },
        }),
    )
    await withViewer(viewer, async ({ get, errors, viewport }) => {
        const [alert] = viewport.findAll(
            (element) => element.getAttribute('role') === 'alert',
        )
        expect(alert?.textContent).toBe('Could not render page 1.')
        expect(get('Page 1').getAttribute('aria-hidden')).toBe('true')
        expect(errors).toEqual([new Error('Damaged page')])
    })
})

clientTest('a new document starts at its first page', async () => {
    const viewer = ready(fakeDocument())
    await withViewer(viewer, async ({ get, press, update, viewport }) => {
        await press('End')
        await press('r')
        await update({ document: ready(fakeDocument()) })
        expect(get('Page number').value).toBe('1')
        expect(viewport.scrollTop).toBe(0)
        // An unturned page has no transform that could move it off whole pixels.
        expect(get('Page 1').parentNode?.style.transform).toBe('')
    })
})

clientTest('opens a document as it asks to be opened', async () => {
    const document = fakeDocument({
        initialView: {
            page: 3,
            zoom: 0.5,
            layout: 'spread',
            sidebar: 'outline',
        },
    })
    await withViewer(ready(document), async ({ get, all, press, update }) => {
        function zoom() {
            return get('Zoom level').textContent
        }
        expect(get('Page number').value).toBe('3')
        expect(zoom()).toBe('50%')
        expect(get('Page layout').textContent).toContain('Two-page')
        expect(all('PDF outline')).toHaveLength(1)

        // The reader can change all of it.
        await press('+')
        expect(zoom()).toBe('67%')
        await press('Home')
        expect(get('Page number').value).toBe('1')

        // The next one does not ask for anything, so it opens as always.
        await update({ document: ready(fakeDocument()) })
        expect(zoom()).toBe('100%')
        expect(get('Page layout').textContent).toContain('Single')
        expect(all('PDF outline')).toEqual([])
        expect(get('Page number').value).toBe('1')
    })
})

clientTest(
    'a document without a wish keeps what the reader chose',
    async () => {
        await withViewer(
            ready(fakeDocument()),
            async ({ get, press, update }) => {
                await press('-')
                const chosen = get('Zoom level').textContent
                expect(chosen).not.toBe('100%')
                await update({ document: ready(fakeDocument()) })
                expect(get('Zoom level').textContent).toBe(chosen)
            },
        )
    },
)

clientTest(
    'a document changes only what it asks for, and nothing after it',
    async () => {
        await withViewer(
            ready(fakeDocument()),
            async ({ get, all, press, update }) => {
                await press('-')
                const chosen = get('Zoom level').textContent
                await update({
                    document: ready(
                        fakeDocument({
                            initialView: { layout: 'spread', page: 2 },
                        }),
                    ),
                })
                expect(get('Zoom level').textContent).toBe(chosen)
                expect(get('Page layout').textContent).toContain('Two-page')
                await update({
                    document: ready(
                        fakeDocument({ initialView: { sidebar: 'outline' } }),
                    ),
                })
                expect(get('Zoom level').textContent).toBe(chosen)
                expect(get('Page layout').textContent).toContain('Single')
                expect(all('PDF outline')).toHaveLength(1)
            },
        )
    },
)

clientTest('a narrow viewer opens no tab for a document', async () => {
    const wish = { initialView: { sidebar: 'outline' } } as const
    await withViewer(
        ready(fakeDocument()),
        async ({ all, viewport, update }) => {
            let element: HostElement | null = viewport
            while (element !== null) {
                element.clientWidth = 400
                element = element.parentNode
            }
            await update({ document: ready(fakeDocument(wish)) })
            expect(all('PDF outline')).toEqual([])
        },
    )
})

clientTest('a hidden viewer decides about the tab when it shows', async () => {
    const wish = { initialView: { sidebar: 'outline' } } as const
    const { ResizeObserver } = globalThis as { ResizeObserver?: unknown }
    const observers = new Set<() => void>()
    class ScriptedObserver {
        readonly report: () => void
        constructor(report: () => void) {
            this.report = report
        }
        observe() {
            observers.add(this.report)
        }
        disconnect() {
            observers.delete(this.report)
        }
    }
    Object.assign(globalThis, { ResizeObserver: ScriptedObserver })
    try {
        await withViewer(
            ready(fakeDocument()),
            async ({ all, viewport, update }) => {
                async function show(width: number) {
                    let element: HostElement | null = viewport
                    while (element !== null) {
                        element.clientWidth = width
                        element = element.parentNode
                    }
                    await React.act(async () => {
                        for (const report of observers) report()
                    })
                }
                for (const [width, tabs] of [
                    [400, 0],
                    [900, 1],
                ] as const) {
                    /* eslint-disable no-await-in-loop -- One document after the other. */
                    await show(0)
                    await update({ document: ready(fakeDocument(wish)) })
                    await show(0)
                    expect(all('PDF outline')).toHaveLength(1)
                    await show(width)
                    expect(all('PDF outline')).toHaveLength(tabs)
                    /* eslint-enable no-await-in-loop */
                }
                // Later, only the reader closes it.
                await show(400)
                expect(all('PDF outline')).toHaveLength(1)
            },
        )
    } finally {
        Object.assign(globalThis, { ResizeObserver })
    }
})

clientTest('sidebar={true} starts closed for every document', async () => {
    await withViewer(
        ready(fakeDocument({ initialView: { sidebar: 'outline' } })),
        async ({ all }) => {
            expect(all('PDF outline')).toEqual([])
        },
        { sidebar: true },
    )
})

clientTest('fits the page that the app opens', async () => {
    const document = fakeDocument({
        initialView: { page: 1, zoom: 'page' },
        getPageSize: (index) =>
            index === 1 ? { width: 1_200, height: 1_600 } : size,
    })
    for (const page of [2, 99]) {
        // eslint-disable-next-line no-await-in-loop -- One viewer at a time.
        await withViewer(
            ready(document, {}),
            async ({ get, viewport }) => {
                await resize(viewport, 2_000)
                const shown = Math.min(page, 3)
                const { height } = get(`Page ${shown}`).parentNode!.parentNode!
                    .style
                expect(Number.parseFloat(String(height))).toBeCloseTo(
                    viewport.clientHeight - 40,
                    0,
                )
            },
            { page },
        )
    }
})

clientTest('fits the whole page if the document asks for it', async () => {
    const document = fakeDocument({ initialView: { zoom: 'page' } })
    await withViewer(ready(document), async ({ get, press, viewport }) => {
        function sheet() {
            return get('Page 1').parentNode!.parentNode!.style
        }
        await resize(viewport, 2_000)
        // The height of the window less the inset on both sides.
        const room = viewport.clientHeight - 40
        expect(Number.parseFloat(String(sheet().height))).toBeCloseTo(room, 0)
        // Turned, the width of the page is its height.
        await press('r')
        expect(Number.parseFloat(String(sheet().height))).toBeCloseTo(room, 0)
        await resize(viewport, 340)
        expect(Number.parseFloat(String(sheet().width))).toBeLessThanOrEqual(
            300,
        )
    })
})

const wishes = {
    page: 3,
    zoom: 0.5,
    layout: 'spread',
    sidebar: 'outline',
} as const

clientTest('the properties of the app come before the document', async () => {
    await withViewer(
        ready(fakeDocument({ initialView: wishes })),
        async ({ get, all }) => {
            expect(get('Page number').value).toBe('2')
            expect(get('Zoom level').textContent).toBe('80%')
            expect(get('Page layout').textContent).toContain('Single')
            expect(all('PDF outline')).toEqual([])
        },
        {
            page: 2,
            initialScale: 0.8,
            initialPageMode: 'single',
            sidebar: 'thumbnails',
        },
    )
})

clientTest(
    'initialView={false} opens every document the same way',
    async () => {
        await withViewer(
            ready(fakeDocument({ initialView: wishes })),
            async ({ get, all }) => {
                expect(get('Page number').value).toBe('1')
                expect(get('Zoom level').textContent).toBe('100%')
                expect(all('PDF outline')).toEqual([])
            },
            { initialView: false },
        )
    },
)

clientTest('no tab opens that the reader could not close', async () => {
    await withViewer(
        ready(fakeDocument({ initialView: { sidebar: 'outline' } })),
        async ({ all }) => {
            expect(all('PDF outline')).toEqual([])
        },
        { toolbar: { sidebar: false } },
    )
})

clientTest('a revision of the same document keeps the place', async () => {
    const session = {}
    const viewer = ready(fakeDocument(), session)
    await withViewer(viewer, async ({ get, press, update }) => {
        await press('PageDown')
        const canvas = get('Page 2')
        await update({
            document: ready(fakeDocument({ pageCount: 2 }), session),
        })
        expect(get('Page number').value).toBe('2')
        expect(get('Page 2')).toBe(canvas)
        expect(canvas.frames).toHaveLength(2)
        expect(get('Page navigation').textContent).toContain('of 2')
    })
})

type Controlled = Pick<ViewerShellProps, 'page' | 'scale' | 'searchQuery'>

/** An app that keeps what the viewer reports, next to its own controls. */
function controllingApp(initial: Controlled) {
    const pages: number[] = []
    const scales: number[] = []
    const queries: string[] = []
    let change: ((values: Controlled) => void) | undefined

    function App(props: ViewerShellProps) {
        const [values, setValues] = React.useState(initial)
        change = (next) => setValues((current) => ({ ...current, ...next }))
        return (
            <ViewerShell
                {...props}
                {...values}
                onPageChange={(page) => {
                    pages.push(page)
                    change?.({ page })
                }}
                onScaleChange={(scale) => {
                    scales.push(scale)
                    change?.({ scale })
                }}
                onSearchQueryChange={(searchQuery) => {
                    queries.push(searchQuery)
                    change?.({ searchQuery })
                }}
            />
        )
    }
    async function set(values: Controlled) {
        return React.act(async () => change?.(values))
    }
    return { App, set, pages, scales, queries }
}

clientTest('the page follows the app and reports where one goes', async () => {
    const { App, set, pages } = controllingApp({ page: 2 })
    const viewer = ready(fakeDocument())
    await withViewer(
        viewer,
        async ({ get, click, press, viewport }) => {
            function page() {
                return get('Page number').value
            }
            expect(page()).toBe('2')
            expect(viewport.scrollTop).toBe(820)
            // The app knows the page it asked for.
            expect(pages).toEqual([])

            await set({ page: 3 })
            expect(page()).toBe('3')
            expect(viewport.scrollTop).toBe(1640)
            expect(pages).toEqual([])

            await click('Previous page')
            await press('Home')
            viewport.scrollTop = 830
            await fire(viewport, 'scroll')
            expect(pages).toEqual([2, 1, 2])
            // The answer of the app does not move the page.
            expect(viewport.scrollTop).toBe(830)

            await set({ page: 1 })
            expect(viewport.scrollTop).toBe(0)
            expect(pages).toEqual([2, 1, 2])
        },
        {},
        App,
    )
})

clientTest('a page outside the document becomes one inside it', async () => {
    for (const [asked, shown] of [
        [99, 3],
        [0, 1],
        [2.7, 2],
        [Number.NaN, 1],
    ] as const) {
        const reported: number[] = []
        // eslint-disable-next-line no-await-in-loop -- One viewer at a time.
        await withViewer(
            ready(fakeDocument()),
            async ({ get }) => {
                expect(get('Page number').value).toBe(String(shown))
                expect(reported).toEqual([shown])
            },
            { page: asked, onPageChange: (page) => void reported.push(page) },
        )
    }
})

clientTest('a late answer does not pull the reader back', async () => {
    const viewer = ready(fakeDocument())
    await withViewer(viewer, async ({ get, press, update, until }) => {
        const pages: number[] = []
        await update({ page: 1, onPageChange: (page) => void pages.push(page) })
        await press('PageDown')
        await press('PageDown')
        expect(pages).toEqual([2, 3])
        await update({ page: 2 })
        expect(get('Page number').value).toBe('3')
        await update({ page: 3 })
        expect(get('Page number').value).toBe('3')

        // Now the app knows page 3, so page 2 is a wish again.
        await update({ page: 2 })
        expect(get('Page number').value).toBe('2')

        // The app stays with a page that the reader has left.
        await press('PageDown')
        await press('Home')
        await update({ page: 3 })
        expect(get('Page number').value).toBe('1')
        await until(() => get('Page number').value === '3')
    })
})

clientTest('a new document opens at the page of the app', async () => {
    const first = fakeDocument()
    await withViewer(
        ready(first),
        async ({ get, press, update }) => {
            function page() {
                return get('Page number').value
            }
            const pages: number[] = []
            function onPageChange(next: number) {
                pages.push(next)
            }
            await update({ onPageChange })
            await update({ document: ready(fakeDocument()) })
            expect(page()).toBe('3')
            expect(pages).toEqual([])

            await update({ document: ready(fakeDocument({ pageCount: 2 })) })
            expect(page()).toBe('2')
            expect(pages).toEqual([2])

            // Without a page from the app, documents open at the first one.
            await update({ page: undefined })
            expect(page()).toBe('2')
            await press('Home')
            await press('PageDown')
            expect(pages).toEqual([2, 1, 2])
            await update({ document: ready(fakeDocument()) })
            expect(page()).toBe('1')
            expect(pages).toEqual([2, 1, 2, 1])
        },
        { page: 3 },
    )
})

clientTest('the zoom follows the app and reports the chosen one', async () => {
    const { App, set, scales } = controllingApp({ scale: 0.5 })
    const viewer = ready(fakeDocument())
    await withViewer(
        viewer,
        async ({ get, click, press }) => {
            function zoom() {
                return get('Zoom level').textContent
            }
            expect(zoom()).toBe('50%')
            await press('PageDown')
            await click('Zoom in')
            const [chosen = 0] = scales
            expect(chosen).toBeGreaterThan(0.5)
            expect(zoom()).toBe(`${Math.round(chosen * 100)}%`)
            expect(get('Page number').value).toBe('2')

            await set({ scale: 2 })
            expect(zoom()).toBe('200%')
            expect(get('Page number').value).toBe('2')
            await press('-')
            expect(scales.slice(1)).toEqual([1.5])

            await set({ scale: 40 })
            expect(zoom()).toBe('400%')
            await set({ scale: 0.1 })
            expect(zoom()).toBe('25%')
            expect(scales.slice(2)).toEqual([4, 0.25])
        },
        {},
        App,
    )
})

clientTest('the zoom stays without an answer from the app', async () => {
    const viewer = ready(fakeDocument())
    const asked: number[] = []
    await withViewer(
        viewer,
        async ({ get, click, press, viewport }) => {
            await press('PageDown')
            const { scrollTop } = viewport
            await click('Zoom in')
            await press('r')
            await press('r')
            expect(get('Zoom level').textContent).toBe('100%')
            expect(asked).toHaveLength(1)
            expect(viewport.scrollTop).toBe(scrollTop)
        },
        { scale: 1, onScaleChange: (scale) => void asked.push(scale) },
    )
})

clientTest(
    'the search follows the app and reports the typed text',
    async () => {
        const { App, set, queries } = controllingApp({ searchQuery: '' })
        const viewer = ready(fakeDocument())
        await withViewer(
            viewer,
            async ({ all, get, click, press, until, viewport }) => {
                expect(all('PDF search')).toEqual([])

                viewport.focus()
                await set({ searchQuery: 'last invoice' })
                function field() {
                    return get('Find in document')
                }
                expect(field().value).toBe('last invoice')
                // The app keeps the focus, for example in its own field.
                expect(viewport.ownerDocument.activeElement).toBe(viewport)
                await until(() => get('Page number').value === '3')
                expect(get('PDF search').textContent).toContain('1 of 1')
                expect(queries).toEqual([])

                await enter(field(), 'invoice')
                expect(field().value).toBe('invoice')
                await until(() =>
                    get('PDF search').textContent.includes('1 of 3'),
                )
                await enter(field(), '')
                expect(all('PDF search')).toHaveLength(1)
                await enter(field(), 'pay')
                await click('Close search')
                expect(queries).toEqual(['invoice', '', 'pay', ''])
                expect(all('PDF search')).toEqual([])

                await press('f', control)
                expect(field().value).toBe('')
                expect(viewport.ownerDocument.activeElement).toBe(field())
                await set({ searchQuery: 'pay' })
                await set({ searchQuery: '' })
                expect(all('PDF search')).toHaveLength(1)
                expect(queries).toHaveLength(4)
            },
            {},
            App,
        )
    },
)

clientTest('an app can search without the built-in field', async () => {
    const viewer = ready(fakeDocument())
    await withViewer(
        viewer,
        async ({ all, until, viewport }) => {
            await until(() => viewport.scrollTop >= 1640)
            expect(all('Find in document')).toEqual([])
        },
        { searchQuery: 'last invoice', toolbar: false },
    )
})

clientTest(
    'reports the search of a viewer that keeps its own text',
    async () => {
        const viewer = ready(fakeDocument())
        await withViewer(viewer, async ({ get, click, press, update }) => {
            const queries: string[] = []
            await update({
                onSearchQueryChange: (query) => void queries.push(query),
            })
            await press('f', control)
            await enter(get('Find in document'), 'pay')
            await click('Close search')
            await press('f', control)
            expect(get('Find in document').value).toBe('pay')
            expect(queries).toEqual(['pay', '', 'pay'])
        })
    },
)

clientTest('shows the progress and asks for a password', async () => {
    const submitted: string[] = []
    function locked(incorrect: boolean): ViewerDocumentState {
        return {
            status: 'password',
            incorrect,
            submit: (password) => void submitted.push(password),
        }
    }
    await withViewer(
        { status: 'opening' },
        async ({ get, update, viewport, press }) => {
            async function show(document: ViewerDocumentState) {
                return update({ document })
            }
            expect(viewport.textContent).toBe('Opening PDF…')
            const loaded = 1536
            await show({ status: 'opening', progress: { loaded } })
            expect(viewport.textContent).toBe('Opening PDF…2 KiB')
            await show({ status: 'opening', progress: { loaded, total: 2048 } })
            expect(viewport.textContent).toBe('Opening PDF…75%')

            await show(locked(false))
            const input = byTag(viewport, 'INPUT')[0]!
            input.enter('wrong')
            await fire(input, 'keydown', { key: 'Enter' })
            expect(input.value).toBe('')
            await show(locked(true))
            expect(viewport.textContent).toContain('Incorrect password')
            input.enter('right')
            await fire(byText(viewport, 'Unlock PDF'), 'click')
            expect(submitted).toEqual(['wrong', 'right'])

            await show({ status: 'failed' })
            expect(viewport.textContent).toBe('Could not open the PDF.')
            const ignored = await press('PageDown')
            expect(ignored.defaultPrevented).toBe(false)
            expect(isDisabled(get('Next page'))).toBe(true)
        },
    )
})

clientTest('switches the theme and follows a new default', async () => {
    const viewer = ready(fakeDocument())
    await withViewer(viewer, async ({ get, update }) => {
        function theme() {
            return get('PDF viewer').getAttribute('data-pdf-theme')
        }
        expect(theme()).toBe('auto')
        await pick(get('Theme'), 'Dark')
        expect(theme()).toBe('dark')
        await update({ theme: 'light' })
        expect(theme()).toBe('light')
    })
})

clientTest('disables the shortcuts of hidden tools', async () => {
    await withViewer(
        ready(fakeDocument()),
        async ({ all, press, viewport }) => {
            expect(all('PDF toolbar')).toEqual([])
            const events = [
                await press('PageDown'),
                await press('r'),
                await press('+'),
                await press('b'),
                await press('f'),
                await press('f', control),
            ]
            for (const event of events)
                expect(event.defaultPrevented).toBe(false)
            expect(viewport.scrollTop).toBe(0)
            expect(all('PDF sidebar')).toEqual([])
        },
        { toolbar: false },
    )
})

/** The reader of an XML source on the page, with the package's copy. */
const pageReader: ViewerInvoiceReader = {
    wasm: new URL(
        '../../../../wasm/pkg/rentnerpdf_invoice.wasm',
        import.meta.url,
    ),
    read: () => Promise.reject(new Error('The page reads the XML')),
}

/** An XML source that the page reads with the package's copy of the reader. */
function xmlSource(
    xml: string | Uint8Array | Blob,
    reader: ViewerInvoiceReader = pageReader,
    write: ViewerLayoutWriter = () =>
        Promise.reject(new Error('No PDF of the invoice')),
): ViewerDocumentState {
    return {
        status: 'xml',
        file: {
            xml: xml instanceof Blob ? xml : invoiceFile(xml).xml,
            reader,
            write,
        },
    }
}

/** The labels of the actions below the invoice. */
function footerLabels(root: HostElement) {
    return root
        .findAll(
            (element) =>
                element.getAttribute('data-pdf-part') === 'invoiceFooter',
        )
        .flatMap((footer) => labels(footer))
}

/** The tools for pages and files that an XML source has no use for. */
const pageTools = [
    'Toggle sidebar',
    'Previous page',
    'Page number',
    'Next page',
    'Zoom out',
    'Zoom in',
    'Search PDF',
    'Rotate clockwise',
    'Download PDF',
    'Print PDF',
    'Page layout',
]

clientTest(
    'shows an XML source as the invoice in place of the pages',
    async () => {
        const xml = fixture('zugferd/factur-x.xml')
        await withViewer(
            xmlSource(xml),
            async ({ all, get, until, viewport, errors }) => {
                const panel = get('Invoice data')
                await until(validated(panel))
                expect(panel.parentNode?.getAttribute('data-pdf-part')).toBe(
                    'invoiceSource',
                )
                expect(fieldRows(byTag(panel, 'DL')[0]!)[0]).toEqual([
                    'Invoice number',
                    'RE-2026-0042',
                ])
                // Without pages, there is nothing to compare the invoice with.
                expect(headings(panel).slice(0, 2)).toEqual([
                    'Validation',
                    'Document',
                ])
                expect(verdictOf(panel)?.textContent).toBe(
                    'Valid: no errors or warnings.',
                )
                expect(headings(panel)).not.toContain(
                    'Comparison with the pages',
                )
                // The pages wait for the next PDF out of sight.
                expect(viewport.getAttribute('hidden')).toBe('')
                expect(viewport.children).toEqual([])
                for (const tool of pageTools) expect(all(tool)).toEqual([])
                expect(all('Enter fullscreen')).toHaveLength(1)
                expect(all('Theme')).toHaveLength(1)
                // The shortcuts of pages and files do nothing.
                for (const [key, modifiers] of [
                    ['PageDown'],
                    ['+'],
                    ['b'],
                    ['r'],
                    ['h'],
                    ['f', control],
                    ['s', control],
                    ['p', control],
                ] as const) {
                    // eslint-disable-next-line no-await-in-loop -- One key after another.
                    const event = await fire(panel, 'keydown', {
                        key,
                        ...modifiers,
                    })
                    expect(event.defaultPrevented).toBe(false)
                }
                expect(all('PDF sidebar')).toEqual([])
                expect(invoiceStyles(get('PDF viewer'))).toHaveLength(1)
                await withPageDocument(async ({ downloads }) => {
                    await fire(
                        byText(panel.parentNode!, 'Download XML'),
                        'click',
                    )
                    expect(downloads[0]?.name).toBe('RE-2026-0042.xml')
                    expect(await downloads[0]!.file).toEqual(xml)
                })
                expect(errors).toEqual([])
            },
            {
                tools: invoiceTools,
                fileName: 'RE-2026-0042',
                // Neither the tab nor the sidebar is needed.
                sidebar: 'thumbnails',
            },
        )
    },
)

clientTest('names the saved XML after the file it came from', async () => {
    const xml = new File(['<Invoice/>'], 'Rechnung 7.xml')
    for (const [source, name] of [
        [xml, 'Rechnung 7.xml'],
        [new File(['<Invoice/>'], 'scan'), 'scan.xml'],
        ['https://example.test/files/RE-7.xml?download', 'RE-7.xml'],
        ['https://example.test/api/invoices/7', 'document.xml'],
    ] as const)
        // eslint-disable-next-line no-await-in-loop -- One viewer after another.
        await withViewer(
            xmlSource(xml),
            async ({ get, until }) => {
                const panel = get('Invoice data')
                await until(() =>
                    labels(panel.parentNode!).includes('Download XML'),
                )
                await withPageDocument(async ({ downloads }) => {
                    await fire(
                        byText(panel.parentNode!, 'Download XML'),
                        'click',
                    )
                    expect(downloads[0]?.name).toBe(name)
                })
            },
            { tools: invoiceTools, source },
        )
})

/** A PDF writer for XML sources that keeps what it is asked to write. */
function pdfWriter(
    pdf: (signal: AbortSignal | undefined) => Promise<Blob> = async () =>
        new Blob(['%PDF-1.7'], { type: 'application/pdf' }),
) {
    const asked: {
        readonly layout: Parameters<ViewerLayoutWriter>[0]
        readonly signal?: AbortSignal
    }[] = []
    function write(
        layout: Parameters<ViewerLayoutWriter>[0],
        { signal }: { readonly signal?: AbortSignal } = {},
    ) {
        asked.push({ layout, signal })
        return pdf(signal)
    }
    return { asked, write }
}

clientTest('saves an XML source as a PDF beside its XML', async () => {
    const xml = fixture('zugferd/factur-x.xml')
    const writer = pdfWriter()
    for (const [props, xmlName, pdfName] of [
        [{ fileName: 'RE-2026-0042' }, 'RE-2026-0042.xml', 'RE-2026-0042.pdf'],
        [
            { source: new File([xml], 'Rechnung 7.XML') },
            'Rechnung 7.XML',
            'Rechnung 7.pdf',
        ],
        [
            { source: 'https://example.test/api/invoices/7' },
            'document.xml',
            'document.pdf',
        ],
    ] as const) {
        writer.asked.length = 0
        // eslint-disable-next-line no-await-in-loop -- One viewer after another.
        await withViewer(
            xmlSource(xml, pageReader, writer.write),
            async ({ get, until, errors }) => {
                const panel = get('Invoice data')
                await until(() => byTag(panel, 'H3').length > 0)
                const footer = panel.parentNode!
                expect(footerLabels(footer)).toEqual([
                    'Download XML',
                    'Download PDF',
                ])
                const button = byText(footer, 'Download PDF')
                expect(button.getAttribute('data-pdf-part')).toBe(
                    'button downloadInvoicePdfButton',
                )
                await withPageDocument(async ({ downloads }) => {
                    await fire(button, 'click')
                    await until(() => downloads.length > 0)
                    expect(downloads[0]?.name).toBe(pdfName)
                    expect(
                        new TextDecoder().decode(await downloads[0]!.file),
                    ).toBe('%PDF-1.7')
                })
                // The page lays out the view of renderXmlInvoice() for the
                // worker, which brings Noto Sans for it.
                const [{ layout }] = writer.asked as [
                    (typeof writer.asked)[number],
                ]
                expect(layout).toMatchObject({
                    fonts: [],
                    hasDefaultFonts: true,
                    fontFallback: [],
                })
                const ir = await layout.ir.text()
                // In English, naming the XML file as the original invoice.
                expect(JSON.parse(ir).meta).toEqual({
                    title: 'Invoice RE-2026-0042',
                    subject: `View of the electronic invoice ${xmlName}`,
                    lang: 'en',
                })
                expect(ir).toContain(
                    new Bun.CryptoHasher('sha256').update(xml).digest('hex'),
                )
                expect(isDisabled(button)).toBe(false)
                expect(errors).toEqual([])
            },
            { tools: invoiceTools, ...props },
        )
    }
})

clientTest(
    'saves the files of an XML source in the language of the viewer',
    async () => {
        const xml = fixture('zugferd/factur-x.xml')
        const writer = pdfWriter()
        const saved: string[] = []
        const { locale: _locale, ...germanTexts } = viewerGerman
        for (const [language, pdfLanguage, pdfButton, reportButton] of [
            [undefined, 'en', 'Download PDF', 'Download report'],
            [viewerGerman, 'de', 'PDF herunterladen', 'Bericht herunterladen'],
            [
                { ...viewerGerman, locale: 'de-AT' },
                'de',
                'PDF herunterladen',
                'Bericht herunterladen',
            ],
            // The locale decides, not the texts of the buttons.
            [germanTexts, 'en', 'PDF herunterladen', 'Bericht herunterladen'],
            [{ locale: 'fr' }, 'en', 'Download PDF', 'Download report'],
        ] as const) {
            writer.asked.length = 0
            // eslint-disable-next-line no-await-in-loop -- One viewer after another.
            await withViewer(
                xmlSource(xml, pageReader, writer.write),
                async ({ until, viewport, errors }) => {
                    const source = partOf(viewport.parentNode!, 'invoiceSource')
                    await until(validated(source))
                    await withPageDocument(async ({ downloads }) => {
                        await fire(byText(source, pdfButton), 'click')
                        await until(() => downloads.length === 1)
                        await fire(byText(source, reportButton), 'click')
                        await until(() => downloads.length === 2)
                        saved.push(
                            new TextDecoder().decode(await downloads[1]!.file),
                        )
                    })
                    const { layout } = writer.asked[0]!
                    expect(JSON.parse(await layout.ir.text()).meta.lang).toBe(
                        pdfLanguage,
                    )
                    expect(errors).toEqual([])
                },
                { tools: invoiceTools, language },
            )
        }
        // Programs read the report, so it is the same in every language.
        expect(saved).toHaveLength(5)
        expect(new Set(saved).size).toBe(1)
    },
)

clientTest(
    'writes one PDF of an XML source at a time and stops it with the source',
    async () => {
        // A PDF that takes until the viewer stops it.
        const writer = pdfWriter(
            (signal) =>
                new Promise((_, reject) =>
                    signal?.addEventListener('abort', () =>
                        reject(signal.reason),
                    ),
                ),
        )
        const source = xmlSource(
            fixture('zugferd/factur-x.xml'),
            pageReader,
            writer.write,
        )
        await withViewer(
            source,
            async ({ all, get, until, update, errors }) => {
                async function shown() {
                    await until(() => all('Invoice data').length > 0)
                    await until(
                        () => byTag(get('Invoice data'), 'H3').length > 0,
                    )
                }
                function button() {
                    return byText(
                        get('Invoice data').parentNode!,
                        'Download PDF',
                    )
                }
                await shown()
                await fire(button(), 'click')
                await until(() => isDisabled(button()))
                expect(button().getAttribute('aria-busy')).toBe('true')
                // The view loads before the worker writes it.
                await until(() => writer.asked.length > 0)
                await fire(button(), 'click')
                expect(writer.asked).toHaveLength(1)
                // Another document stops the PDF without an error.
                await update({ document: ready(fakeDocument()) })
                expect(writer.asked[0]?.signal?.aborted).toBe(true)
                await update({ document: source })
                await shown()
                expect(isDisabled(button())).toBe(false)
                expect(errors).toEqual([])
            },
            { tools: invoiceTools },
        )
    },
)

clientTest('says why the PDF of an XML source failed', async () => {
    const failure = new Error('The PDF writer did not load')
    const writer = pdfWriter(() => Promise.reject(failure))
    await withViewer(
        xmlSource(fixture('zugferd/factur-x.xml'), pageReader, writer.write),
        async ({ get, until, errors }) => {
            const panel = get('Invoice data')
            await until(() => byTag(panel, 'H3').length > 0)
            const button = byText(panel.parentNode!, 'Download PDF')
            await withPageDocument(async ({ downloads }) => {
                await fire(button, 'click')
                await until(() => errors.length > 0)
                expect(downloads).toEqual([])
            })
            expect(errors).toEqual([failure])
            expect(isDisabled(button)).toBe(false)
        },
        { tools: invoiceTools },
    )
})

clientTest('says what is wrong with an XML source', async () => {
    const failure = new Error('no reader')
    const cases = [
        [
            '<Order xmlns="urn:oasis:names:specification:ubl:schema:xsd:Order-2"/>',
            'This XML file contains no invoice that the viewer can show.',
        ],
        // ZUGFeRD 1.0 is an invoice of another kind.
        [
            '<r:CrossIndustryDocument xmlns:r="urn:ferd:CrossIndustryDocument:invoice:1p0"/>',
            'This XML file contains no invoice that the viewer can show.',
        ],
        ['<Invoice><ID>1</Invoice>', 'This XML file is damaged.'],
        [
            '<?xml version="1.0"?><!DOCTYPE Invoice><Invoice/>',
            'This XML file is damaged.',
        ],
        [
            '<?xml version="1.0" encoding="Shift_JIS"?><Invoice/>',
            'This XML file uses the encoding Shift_JIS, which is not supported.',
        ],
        // A file whose bytes the reader cannot get.
        [
            new (class extends Blob {
                override arrayBuffer(): Promise<ArrayBuffer> {
                    return Promise.reject(failure)
                }
            })(['<Invoice/>']),
            'Could not read the XML file.',
        ],
    ] as const
    for (const [xml, message] of cases)
        // eslint-disable-next-line no-await-in-loop -- One viewer after another.
        await withViewer(
            xmlSource(xml),
            async ({ get, until, errors }) => {
                const panel = get('Invoice data')
                await until(() => panel.textContent === message)
                expect(
                    byTag(panel, 'P')[0]?.getAttribute('data-pdf-part'),
                ).toBe('message')
                // Only an invoice that the viewer shows becomes a PDF.
                expect(footerLabels(panel.parentNode!)).toEqual([
                    'Download XML',
                ])
                expect(errors).toEqual(xml instanceof Blob ? [failure] : [])
            },
            { tools: invoiceTools },
        )
})

clientTest(
    'reads an XML source in a worker where the page cannot',
    async () => {
        const xml = fixture('e-invoices/all-fields-credit-note.ubl.xml')
        const { reader, asked } = workerReader()
        await withViewer(
            xmlSource(xml, reader),
            async ({ get, until, errors }) => {
                const panel = get('Invoice data')
                await until(validated(panel))
                expect(
                    Object.fromEntries(fieldRows(byTag(panel, 'DL')[0]!)),
                ).toMatchObject({
                    'Invoice number': 'CN-2026-0099',
                    'Document type': 'Credit note (381)',
                    Syntax: 'UBL credit note',
                })
                expect(verdictOf(panel)?.textContent).toBe(
                    'Invalid: 3 errors, 1 warning.',
                )
                expect(asked).toEqual([
                    ['read', new Uint8Array(xml)],
                    ['validate', new Uint8Array(xml)],
                ])
                expect(errors).toEqual([])
            },
            { tools: invoiceTools },
        )
    },
)

clientTest('shows the pages of a PDF that follows an XML source', async () => {
    const xml = xmlSource(fixture('zugferd/factur-x.xml'))
    await withViewer(
        xml,
        async ({ all, get, until, update, viewport }) => {
            await until(() => byTag(get('Invoice data'), 'H3').length > 0)
            await update({ document: ready(fakeDocument()) })
            expect(viewport.getAttribute('hidden')).toBeUndefined()
            expect(all('Invoice data')).toEqual([])
            await until(() => all('Page 1').length > 0)
            expect(all('Toggle sidebar')).toHaveLength(1)
            await update({ document: xml })
            await until(() => all('Invoice data').length > 0)
            expect(viewport.getAttribute('hidden')).toBe('')
        },
        { tools: invoiceTools },
    )
})
