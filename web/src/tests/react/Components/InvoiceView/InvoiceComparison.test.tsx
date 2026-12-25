/** @jsxImportSource react */
import { expect, test } from 'bun:test'
import * as React from 'react'
import type { XmlInvoice } from '../../../../invoice/Types/xml-invoice.types.ts'
import { InvoiceView } from '../../../../react/Components/InvoiceView/InvoiceView.tsx'
import type { InvoicePages } from '../../../../react/Components/InvoiceView/Types/invoice-comparison.types.ts'
import { emptyAnnotations } from '../../../../react/Components/PdfViewer/Hooks/useViewerAnnotations.ts'
import type { ViewerAnnotation } from '../../../../react/Components/PdfViewer/Types/viewer-annotations.types.ts'
import { viewerParts } from '../../../../react/Components/PdfViewer/viewer-styles.ts'
import type { PdfTextRun, PdfViewerDocument } from '../../../../viewer/core.ts'
import {
    fire,
    screenOf,
    withReactRoot,
    type HostElement,
} from '../../client-root.ts'
import {
    facturXml,
    germanPage,
    invoiceOf,
    runsOf,
    type PageLine,
} from './invoice-pages.ts'

// React exposes act() in its development build.
const clientTest = test.skipIf(process.env.NODE_ENV === 'production')

/** The calls the tab makes to the reader. */
interface Calls {
    readonly jumps: unknown[][]
    readonly marks: (readonly ViewerAnnotation[])[]
    readonly errors: unknown[]
}

/** A document whose pages have these lines; `undefined` fails to read. */
function documentOf(
    pages: readonly (readonly PageLine[] | undefined)[],
): PdfViewerDocument {
    const document: Pick<PdfViewerDocument, 'pageCount' | 'getPageContent'> = {
        pageCount: pages.length,
        getPageContent: async (page) => {
            const lines = pages[page]
            if (!lines) throw new Error(`Page ${page + 1} cannot be read.`)
            const text: PdfTextRun[] = runsOf(lines)
            return { text, links: [], fields: [] }
        },
    }
    return document as PdfViewerDocument
}

function byTag(element: HostElement, tag: string) {
    return element.findAll(({ tagName }) => tagName === tag)
}

function summaryOf(view: HostElement) {
    return view.findAll(
        (element) => element.getAttribute('role') === 'status',
    )[0]!.textContent
}

async function withComparison(
    invoice: XmlInvoice,
    document: PdfViewerDocument,
    run: (view: HostElement, calls: Calls) => Promise<void>,
): Promise<Calls> {
    const calls: Calls = { jumps: [], marks: [], errors: [] }
    const pages: InvoicePages = {
        document,
        goToPage: (...jump) => calls.jumps.push(jump),
        onMarks: (marks) => calls.marks.push(marks),
        onError: (error) => calls.errors.push(error),
    }
    await withReactRoot(async (root, container) => {
        await React.act(async () =>
            root.render(
                <InvoiceView
                    part={viewerParts()}
                    invoice={invoice}
                    pages={pages}
                    onError={pages.onError}
                />,
            ),
        )
        await screenOf(container).until(
            () => !summaryOf(container).startsWith('Reading'),
        )
        await run(container, calls)
    })
    return calls
}

clientTest(
    'compares the invoice with the pages before its sections',
    async () => {
        const invoice = await invoiceOf(facturXml())
        const calls = await withComparison(
            invoice,
            documentOf([germanPage.slice(0, 10), germanPage.slice(10)]),
            async (view, { marks, jumps }) => {
                expect(
                    byTag(view, 'H3')
                        .slice(0, 2)
                        .map(({ textContent }) => textContent),
                ).toEqual(['Comparison with the pages', 'Document'])
                expect(summaryOf(view)).toBe('15 matching')
                expect(view.textContent).toContain(
                    'it does not replace a validation of the invoice',
                )
                const list = byTag(view, 'UL')[0]!
                const items = byTag(list, 'LI')
                expect(items).toHaveLength(15)
                expect(items[0]!.getAttribute('data-status')).toBe('match')
                expect(items[0]!.textContent).toContain('Invoice number')
                expect(items[0]!.textContent).toContain('Matches')
                // The marks of the values are on the pages.
                expect(marks.at(-1)!.length).toBeGreaterThan(10)
                const screen = screenOf(view)
                await fire(screen.get('Amount due on page 2'), 'click')
                await fire(screen.get('Invoice number on page 1'), 'click')
                expect(jumps.map(([page]) => page)).toEqual([1, 0])
                for (const [, top, left] of jumps) {
                    expect(top).toBeNumber()
                    expect(left).toBeNumber()
                }
            },
        )
        // Closing the tab takes the marks off the pages.
        expect(calls.marks.at(-1)).toBe(emptyAnnotations)
        expect(calls.errors).toEqual([])
    },
)

clientTest('shows the values that differ first, with their page', async () => {
    const invoice = await invoiceOf(facturXml())
    const page = germanPage.map((line, index) =>
        index === 12 ? ['Rechnungsbetrag', '893,85 €'] : line,
    )
    await withComparison(invoice, documentOf([page]), async (view) => {
        expect(summaryOf(view)).toBe('2 different, 13 matching')
        const [first] = byTag(byTag(view, 'UL')[0]!, 'LI')
        expect(first!.getAttribute('data-status')).toBe('different')
        expect(first!.textContent).toContain('Differs')
        expect(first!.textContent).toContain('The page shows “893,85”.')
        expect(screenOf(view).all('Total with VAT on page 1')).toHaveLength(1)
    })
})

clientTest('counts a page it cannot read as one without text', async () => {
    const invoice = await invoiceOf(facturXml())
    const calls = await withComparison(
        invoice,
        documentOf([undefined]),
        async (view) => {
            expect(summaryOf(view)).toBe('15 not comparable')
            expect(view.textContent).toContain(
                'The pages have no text to compare, as in a scan.',
            )
            expect(
                byTag(view, 'BUTTON').map(({ textContent }) => textContent),
            ).not.toContain('Page 1')
        },
    )
    expect(calls.errors).toHaveLength(1)
})
