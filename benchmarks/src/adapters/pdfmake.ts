import { createRequire } from 'node:module'
import type {
    Content,
    TDocumentDefinitions,
    TableCell,
} from 'pdfmake/interfaces'
import { pageLabel } from '../lib/invoice.ts'
import type { InvoiceView } from '../scenarios/Types/invoice-view.ts'
import type { ReportData } from '../scenarios/Types/report.ts'
import type { Scenario } from '../scenarios/Types/scenario.ts'
import type { Adapter } from './Types/adapter.ts'

// pdfmake's server build is CommonJS and exports an instance, so it is loaded
// with require(); a namespace import would not expose its methods in Node.
const pdfmake: typeof import('pdfmake') = createRequire(import.meta.url)(
    'pdfmake',
)

const muted = '#6b7280'

const percentWidths = (view: InvoiceView): string[] => {
    const total = view.columns.reduce((sum, column) => sum + column.weight, 0)
    return view.columns.map(
        (column) => `${((column.weight / total) * 100).toFixed(2)}%`,
    )
}

const row = (view: InvoiceView, values: readonly string[]): TableCell[] =>
    view.columns.map((column, index) => ({
        text: values[index] ?? '',
        alignment: column.align,
    }))

const invoiceDocument = (
    view: InvoiceView,
    logoDataUrl: string,
): TDocumentDefinitions => {
    const content: Content[] = [
        {
            columns: [
                { image: 'logo', width: 120, height: 36 },
                {
                    alignment: 'right',
                    stack: view.supplierLines.map((line, index) => ({
                        text: line,
                        bold: index === 0,
                    })),
                },
            ],
            margin: [0, 0, 0, 28],
        },
        {
            text: view.senderLine,
            fontSize: 7,
            color: muted,
            margin: [0, 0, 0, 6],
        },
        {
            columns: [
                { stack: [...view.recipientLines] },
                {
                    width: 'auto',
                    layout: 'noBorders',
                    table: {
                        body: view.meta.map(([label, value]) => [
                            { text: label, color: muted },
                            value,
                        ]),
                    },
                },
            ],
            margin: [0, 0, 0, 24],
        },
        {
            text: view.title,
            fontSize: 16,
            bold: true,
            margin: [0, 0, 0, 12],
        },
        {
            table: {
                headerRows: 1,
                widths: percentWidths(view),
                body: [
                    view.columns.map((column) => ({
                        text: column.header,
                        alignment: column.align,
                        bold: true,
                    })),
                    ...view.rows.map((values) => row(view, values)),
                ],
            },
            layout: {
                hLineWidth: (index) => (index === 1 ? 1 : 0),
                vLineWidth: () => 0,
                fillColor: (index) =>
                    index > 0 && index % 2 === 0 ? '#f3f4f6' : null,
            },
        },
        {
            columns: [
                { width: '*', text: '' },
                {
                    width: 200,
                    layout: 'noBorders',
                    table: {
                        widths: ['*', 'auto'],
                        body: view.totals.map(([label, value], index) => {
                            const bold = index === view.totals.length - 1
                            return [
                                { text: label, bold },
                                { text: value, bold, alignment: 'right' },
                            ]
                        }),
                    },
                },
            ],
            margin: [0, 10, 0, 0],
        },
    ]
    return {
        info: { title: view.title },
        pageSize: 'A4',
        pageMargins: [57, 42, 57, 64],
        defaultStyle: { font: 'Roboto', fontSize: 9 },
        images: { logo: logoDataUrl },
        content,
        footer: (currentPage, pageCount) => ({
            columns: [
                { text: view.footerLine },
                {
                    text: pageLabel(currentPage, pageCount),
                    alignment: 'right',
                    width: 'auto',
                },
            ],
            fontSize: 7,
            color: muted,
            margin: [57, 28, 57, 0],
        }),
    }
}

// pdfmake's lineHeight scales the font's own line height (11.72 pt for
// Roboto at 10 pt), so 1.2 gives the 14 pt lines of the other adapters.
// Chapters start on new pages. S3 has no keep-with-next: pdfmake's only way
// to keep a heading with the next block, the `pageBreakBefore` hook, re-runs
// the layout and would make S3 about six times slower.
const reportDocument = (report: ReportData): TDocumentDefinitions => ({
    info: { title: report.title },
    pageSize: 'A4',
    pageMargins: [57, 42, 57, 64],
    defaultStyle: { font: 'Roboto', fontSize: 10, lineHeight: 1.2 },
    styles: {
        chapter: { fontSize: 18, bold: true, margin: [0, 0, 0, 12] },
        section: { fontSize: 12, bold: true, margin: [0, 10, 0, 4] },
        paragraph: { margin: [0, 0, 0, 6] },
    },
    content: report.chapters.flatMap((chapter, index): Content[] => [
        {
            text: chapter.title,
            style: 'chapter',
            ...(index > 0 ? { pageBreak: 'before' as const } : {}),
        },
        { text: chapter.intro, style: 'paragraph' },
        ...chapter.sections.flatMap((section): Content[] => [
            { text: section.heading, style: 'section' },
            ...section.paragraphs.map((paragraph): Content => ({
                text: paragraph,
                style: 'paragraph',
            })),
        ]),
    ]),
})

const document = (
    scenario: Scenario,
    logoDataUrl: string,
): TDocumentDefinitions => {
    switch (scenario.kind) {
        case 'hello':
            return helloDocument(scenario.text)
        case 'invoice':
            return invoiceDocument(scenario.view, logoDataUrl)
        case 'report':
            return reportDocument(scenario.report)
    }
}

const helloDocument = (text: string): TDocumentDefinitions => ({
    info: { title: 'Hello world' },
    pageSize: 'A4',
    pageMargins: [57, 42, 57, 64],
    defaultStyle: { font: 'Roboto', fontSize: 12 },
    content: [{ text }],
})

export const pdfmakeAdapter: Adapter = {
    setup: async (assets) => {
        // Fonts and images arrive as bytes, so remote and local access stay off
        // (pdfmake's documented server-side hardening).
        pdfmake.setUrlAccessPolicy(() => false)
        pdfmake.setLocalAccessPolicy(() => false)
        const regular = Buffer.from(assets.fonts.regular.bytes)
        pdfmake.setFonts({
            Roboto: {
                normal: regular,
                bold: Buffer.from(assets.fonts.bold.bytes),
                italics: regular,
                bolditalics: regular,
            },
        })
        const logoDataUrl = `data:image/png;base64,${Buffer.from(assets.logo.png).toString('base64')}`
        return {
            render: async (scenario) =>
                pdfmake.createPdf(document(scenario, logoDataUrl)).getBuffer(),
        }
    },
}
