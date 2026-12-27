// Snippets of docs/migrating-from-pdfmake.md: the RentnerPDF side of each
// pdfmake concept, written with the factories, which are closest to a
// pdfmake document definition. Placeholder data only.
import { sampleInvoice, type Invoice, type Item } from './invoice.tsx'

// #region definition
import {
    document,
    page,
    pageNumber,
    text,
    totalPages,
    view,
} from '@rentnerkev/pdf'

// styles: { title: { fontSize: 16, bold: true }, … } → class strings
const styles = {
    title: 'mb-[12pt] text-[16pt] font-bold',
    muted: 'text-[7pt] text-gray-500',
}

const confirmation = document(
    // info: { title, author } and language → Document metadata
    { title: 'Order confirmation 2026-001', author: 'Muster GmbH', lang: 'en' },
    [
        page(
            {
                size: 'A4',
                // pageMargins and defaultStyle → page classes; the footer
                // sits inside the bottom padding
                className: 'px-[57pt] pt-[42pt] pb-[28pt] text-[9pt]',
                // footer: (currentPage, pageCount) => … → placeholders
                footer: text({ className: `text-right ${styles.muted}` }, [
                    'Page ',
                    pageNumber(),
                    ' of ',
                    totalPages(),
                ]),
            },
            [
                text({ className: styles.title }, 'Order confirmation'),
                // columns with widths '*' and 120 → a flex row
                view({ className: 'flex gap-[10pt]' }, [
                    text({ className: 'flex-1' }, 'Muster GmbH'),
                    text({ className: 'w-[120pt] text-right' }, '2026-001'),
                ]),
            ],
        ),
    ],
)
// #endregion definition

// #region content
import { readFile } from 'node:fs/promises'
import { image, keep, link, pageBreak, svg } from '@rentnerkev/pdf'

const logo = await readFile('logo.png') // or the data URL of images: { logo: 'data:…' }
const seal = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 40">
    <circle cx="20" cy="20" r="18" fill="#0f766e" />
</svg>`

const content = [
    // stack → a view: a block box whose children stack
    view({}, [text('Muster GmbH'), text('Musterstraße 1')]),
    // ul → a list of rows; the bullet is text you write
    view(
        { role: 'list', className: 'my-[6pt]' },
        ['Consulting', 'Hosting'].map((item) =>
            view({ role: 'listitem', className: 'flex gap-[4pt]' }, [
                text({ role: 'label' }, '•'),
                text(item),
            ]),
        ),
    ),
    // image with fit: [120, 60] → both sizes and object-contain
    image({
        src: logo,
        alt: 'Logo',
        className: 'h-[60pt] w-[120pt] object-contain',
    }),
    // svg → the same markup
    svg({ src: seal, alt: 'Seal', className: 'size-10' }),
    // link → a link around a box; linkToDestination → '#id'
    link({ href: 'https://example.com' }, [text('example.com')]),
    link({ href: '#terms' }, [text('See the terms')]),
    // pageBreak: 'before' → pageBreak() in front of the node
    pageBreak(),
    // headlineLevel and a pageBreakBefore callback → keep it with the next
    keep({ withNext: true }, [
        text({ id: 'terms', role: 'h2', className: 'font-bold' }, 'Terms'),
    ]),
    // unbreakable: true → keep()
    keep({}, [text('Payable within 14 days.'), text('Without deduction.')]),
]

const brochure = document({ title: 'Brochure', lang: 'en' }, [
    page({ size: 'A4', className: 'p-page' }, content),
])
// #endregion content

// #region table
import { cell, numberFormat, row, table } from '@rentnerkev/pdf'

const euro = numberFormat('de-DE', 'EUR')

// table: { headerRows: 1, widths: ['*', 'auto', 80], body } with a zebra
// fillColor layout → columns, a header row and row classes
const items = table(
    {
        columns: [
            { width: '1fr' },
            { width: 'auto', align: 'right' },
            { width: 80, align: 'right', format: euro },
        ],
        cellClassName: 'px-[4pt] py-[2pt]',
    },
    [
        row({ header: true, className: 'border-b font-bold' }, [
            cell({}, 'Item'),
            cell({}, 'Qty'),
            cell({}, 'Amount'),
        ]),
        row({ className: 'even:bg-gray-100' }, [
            cell({}, 'Consulting'),
            cell({}, '8'),
            cell({ value: 120_000 }), // integer cents, written with the format
        ]),
        row({ className: 'even:bg-gray-100' }, [
            cell({ colSpan: 2 }, 'Travel expenses (flat rate)'),
            cell({ value: 14_550 }),
        ]),
    ],
)

const order = document({ title: 'Order', lang: 'en' }, [
    page({ size: 'A4', className: 'p-page text-[9pt]' }, [items]),
])
// #endregion table

// #region fonts
import { createEngine } from '@rentnerkev/pdf'

// One engine per process; the first font's family is the default family,
// and font-bold picks the bold file of that family.
const engine = await createEngine({
    fonts: [
        await readFile('fonts/Brand-Regular.ttf'),
        await readFile('fonts/Brand-Bold.ttf'),
    ],
})
// #endregion fonts

// #region render
import { writeFile } from 'node:fs/promises'
import { pdfResponse } from '@rentnerkev/pdf'

// createPdf(definition).getBuffer() → a Uint8Array
const pdf = await engine.render(confirmation)
await writeFile('order-confirmation.pdf', pdf)

// getStream() → a ReadableStream, for example as a response body
const response = pdfResponse(engine.renderToStream(confirmation), {
    filename: 'order-confirmation.pdf',
})

// One createPdf() per document → renderMany() keeps every core busy
let pages = 0
for await (const result of engine.renderMany([brochure, order])) {
    if (result.ok) pages += result.pageCount
}
// #endregion render

// #region invoice
import { type TableColumn } from '@rentnerkev/pdf'

// Amounts stay integer cents; the engine writes them with the format.
type Line = Item & { readonly amountCents: number }
const columns = [
    { key: 'position', header: 'Pos', width: '1fr', align: 'right' },
    { key: 'description', header: 'Description', width: '8fr' },
    { key: 'quantity', header: 'Qty', width: '1.5fr', align: 'right' },
    {
        key: 'unitPriceCents',
        header: 'Unit price',
        width: '3fr',
        align: 'right',
        format: euro,
    },
    {
        key: 'amountCents',
        header: 'Amount',
        width: '3fr',
        align: 'right',
        format: euro,
    },
] satisfies TableColumn<Line>[]

function invoiceDocument(invoice: Invoice) {
    const lines = invoice.items.map((item) => ({
        ...item,
        amountCents: item.quantity * item.unitPriceCents,
    }))
    const net = lines.reduce((sum, line) => sum + line.amountCents, 0)
    const vat = Math.round((net * invoice.vatPercent) / 100)
    const footer = view(
        { className: 'flex justify-between text-[7pt] text-gray-500' },
        [
            text(invoice.bank),
            text(['Page ', pageNumber(), ' of ', totalPages()]),
        ],
    )
    return document({ title: `Invoice ${invoice.number}`, lang: 'en' }, [
        page(
            {
                size: 'A4',
                className:
                    'px-[57pt] pt-[42pt] pb-[28pt] text-[9pt] leading-[normal]',
                footer,
            },
            [
                view({ className: 'mb-[28pt] flex justify-between' }, [
                    image({ src: logo, alt: 'Logo', className: 'w-[120pt]' }),
                    view(
                        { className: 'text-right' },
                        invoice.supplier.map((line, index) =>
                            text(
                                index === 0 ? { className: 'font-bold' } : {},
                                line,
                            ),
                        ),
                    ),
                ]),
                text(
                    { className: 'mb-[6pt] text-[7pt] text-gray-500' },
                    invoice.supplier.join(' · '),
                ),
                view({ className: 'mb-[24pt] flex justify-between' }, [
                    view(
                        {},
                        invoice.customer.map((line) => text(line)),
                    ),
                    view({}, [
                        text(`Invoice date: ${invoice.date}`),
                        text(`Customer no.: ${invoice.customerNumber}`),
                    ]),
                ]),
                text(
                    {
                        role: 'h1',
                        className: 'mb-[12pt] text-[16pt] font-bold',
                    },
                    `Invoice ${invoice.number}`,
                ),
                table({
                    data: lines,
                    columns,
                    cellClassName: 'px-[3pt] py-[3pt]',
                    headerClassName: 'border-b border-gray-900 font-bold',
                    rowClassName: 'even:bg-gray-100',
                }),
                table(
                    {
                        columns: [
                            { width: '1fr' },
                            { align: 'right', format: euro },
                        ],
                        cellClassName: 'py-[2pt]',
                        className: 'mt-[10pt] ml-auto w-[200pt]',
                    },
                    [
                        row({}, [cell({}, 'Net'), cell({ value: net })]),
                        row({}, [
                            cell({}, `VAT ${invoice.vatPercent} %`),
                            cell({ value: vat }),
                        ]),
                        row({ className: 'font-bold' }, [
                            cell({}, 'Total'),
                            cell({ value: net + vat }),
                        ]),
                    ],
                ),
            ],
        ),
    ])
}

const invoicePdf = await engine.render(invoiceDocument(sampleInvoice))
// #endregion invoice

export {
    brochure,
    confirmation,
    engine,
    invoiceDocument,
    invoicePdf,
    order,
    pages,
    pdf,
    response,
}
