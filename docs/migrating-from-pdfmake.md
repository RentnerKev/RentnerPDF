# Migrating from pdfmake

How pdfmake (0.3) document definitions map to RentnerPDF. The [usage guide](usage.md) documents everything referenced here. RentnerPDF code blocks are type-checked and rendered by `bun test` ([`web/src/tests/docs/`](../web/src/tests/docs/)). pdfmake blocks are not; they were type-checked and rendered by hand with pdfmake 0.3.15, the version of the [benchmark harness](../benchmarks/README.md).

A pdfmake document is one definition object; RentnerPDF describes it with components (JSX) or with the **factories** (`document()`, `page()`, `view()`, `text()`, `table()`, …). The factories are plain function calls without a build step, so they are the closest match for code that builds definitions; this guide uses them. JSX and React take the same props ([authoring paths](usage.md#authoring-paths)).

## Differences that change output

| Topic          | pdfmake                                                           | RentnerPDF                                                                                                                    |
| -------------- | ----------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------- |
| Document model | One definition; `content` flows down the pages                    | `document()` → `page()` templates → boxes; each page template's content flows onto as many pages as it needs                  |
| Layout         | `stack`, `columns` and tables                                     | Block, flex and grid layout (`flex`, `grid grid-cols-[…]`) and tables                                                         |
| Styles         | `styles` dictionary, `style` names, inline properties             | Tailwind CSS v4 classes in `className` and typed `style`; reusable styles are class strings or functions                      |
| Units          | Points                                                            | Points in typed `style`; classes use CSS units: `px` = 0.75 pt, `p-4` = 1 rem = 12 pt; `p-[12pt]` for exact points            |
| Line height    | The font's line height × `lineHeight`                             | 1.5 (Tailwind's preflight); `leading-[normal]` restores the font's metrics                                                    |
| Default font   | Roboto, configured by you on the server (`vfs_fonts` in browsers) | Noto Sans, bundled, embedded and subset                                                                                       |
| Header, footer | Functions in the page margins: `(currentPage, pageCount) => …`    | `header`/`footer` content with `pageNumber()`/`totalPages()` placeholders, inside the page padding; no function runs per page |
| Assets         | Data URLs, file paths or URLs (access policies)                   | Bytes: read or fetch files before rendering. Pictures and fonts also take data URLs                                           |
| Money          | Formatted strings                                                 | Formatted strings work; tables can also take integer cents and a `format`                                                     |
| Rendering      | JavaScript on the calling thread                                  | Rust engine: native off the event loop on its own threads, or WebAssembly ([compatibility](usage.md#compatibility))           |

## Document definition

<!-- not-checked: pdfmake 0.3.15 -->

```ts
const confirmation: TDocumentDefinitions = {
    info: { title: 'Order confirmation 2026-001', author: 'Muster GmbH' },
    language: 'en',
    pageSize: 'A4',
    pageMargins: [57, 42, 57, 64],
    defaultStyle: { font: 'Brand', fontSize: 9 },
    styles: {
        title: { fontSize: 16, bold: true, margin: [0, 0, 0, 12] },
        muted: { fontSize: 7, color: '#6b7280' },
    },
    footer: (currentPage, pageCount) => ({
        text: `Page ${currentPage} of ${pageCount}`,
        style: 'muted',
        alignment: 'right',
        margin: [57, 28, 57, 0],
    }),
    content: [
        { text: 'Order confirmation', style: 'title' },
        {
            columns: [
                { width: '*', text: 'Muster GmbH' },
                { width: 120, text: '2026-001', alignment: 'right' },
            ],
            columnGap: 10,
        },
    ],
}
```

<!-- snippet: web/src/tests/docs/migration/pdfmake.ts#definition -->

```ts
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
```

| pdfmake                                                      | RentnerPDF                                                                                                                                                                                                                                                                                                      |
| ------------------------------------------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `info` (`title`, `author`, `subject`, `keywords`, `creator`) | `document()` attributes (`keywords` as `string[]`); the producer is always RentnerPDF                                                                                                                                                                                                                           |
| `language`                                                   | `lang` on the document, or on any node for text in another language                                                                                                                                                                                                                                             |
| `pageSize`, `pageOrientation`                                | `page({ size, orientation })`; a new `page()` template for another size or orientation                                                                                                                                                                                                                          |
| `pageMargins`                                                | Page padding classes (`px-[57pt] pt-[42pt] pb-[28pt]` or `p-page` for 20 mm); `header` and `footer` sit inside the padding                                                                                                                                                                                      |
| `defaultStyle`                                               | Classes on the page template (`text-[9pt]`); inherited properties pass down like in CSS. The default family is the first font's                                                                                                                                                                                 |
| `styles` and `style: 'name'`                                 | Class strings (`styles.title`), combined with `clsx` or `cn()`; or a function that returns the node                                                                                                                                                                                                             |
| `header`, `footer`                                           | `page({ header, footer })`; `first`, `odd`, `even` and `last` change them on those pages, `null` removes them                                                                                                                                                                                                   |
| `background`                                                 | `page({ background: bytes })` for an image or SVG behind every page, `letterhead: { src: pdfBytes }` for a page of a PDF                                                                                                                                                                                        |
| `watermark`                                                  | `-rotate-45` text in an `absolute` box of the `header`, which repeats on every page ([watermarks](usage.md#watermarks))                                                                                                                                                                                         |
| `patterns`                                                   | SVG markup as the [`background`](usage.md#images-behind-boxes) of a box, a row or a cell                                                                                                                                                                                                                        |
| `pageBreakBefore` callback                                   | No callback: `keep()`, `keep({ withNext: true })`, `widows-*`/`orphans-*`; `renderDetailed()` explains every break it made                                                                                                                                                                                      |
| `subset: 'PDF/A-3b'`, `version`                              | `standard: 'pdf-a-3b'` (PDF/A-1 to PDF/A-4, for example `'pdf-a-2b'` or `'pdf-a-4f'`) ([PDF/A](usage.md#pdfa-and-attachments))                                                                                                                                                                                  |
| `subset: 'PDF/UA'`, `tagged`, `displayTitle`                 | `standard: 'pdf-ua-1'` or `tagged: true`; the structure tree comes from roles ([accessibility](usage.md#accessibility))                                                                                                                                                                                         |
| `files`, `attachments`, the `attachment` node                | `attachments` on the document, with `mimeType`, `description` and `relationship`; no file-attachment annotations                                                                                                                                                                                                |
| `compress`                                                   | Always compressed                                                                                                                                                                                                                                                                                               |
| `userPassword`, `ownerPassword`, `permissions`               | `encryption: { userPassword, ownerPassword, permissions }` of `render()`, always with AES-256. What `permissions` does not name is allowed, while pdfmake forbids it. Only `assemble` follows `modify`, and `fillForms` follows `annotate`, unless you set them ([password](usage.md#password-and-permissions)) |

## Content nodes

<!-- not-checked: pdfmake 0.3.15 -->

```ts
const brochure: TDocumentDefinitions = {
    images: { logo: `data:image/png;base64,${logo.toString('base64')}` },
    content: [
        { stack: ['Muster GmbH', 'Musterstraße 1'] },
        { ul: ['Consulting', 'Hosting'], margin: [0, 6, 0, 6] },
        { image: 'logo', fit: [120, 60] },
        { svg: seal, width: 30 },
        { text: 'example.com', link: 'https://example.com' },
        { text: 'See the terms', linkToDestination: 'terms' },
        {
            text: 'Terms',
            id: 'terms',
            bold: true,
            headlineLevel: 2,
            pageBreak: 'before',
        },
        {
            stack: ['Payable within 14 days.', 'Without deduction.'],
            unbreakable: true,
        },
    ],
    // Moves a heading to the next page when nothing follows it on this one.
    pageBreakBefore: (node, nodes) =>
        node.headlineLevel === 2 &&
        nodes.getFollowingNodesOnPage().length === 0,
}
```

<!-- snippet: web/src/tests/docs/migration/pdfmake.ts#content -->

```ts
import { readFile } from 'node:fs/promises'
import { image, keep, link, pageBreak, svg } from '@rentnerkev/pdf'

const logo = await readFile('logo.png') // or the data URL of images: { logo: 'data:…' }
const seal = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 40">
    <circle cx="20" cy="20" r="18" fill="#0f766e" />
</svg>`

const content = [
    // stack → a view: a block box whose children stack
    view({}, [text('Muster GmbH'), text('Musterstraße 1')]),
    // ul → a list with list-disc; ol → list-decimal, start → start
    view(
        { role: 'list', className: 'my-[6pt] list-disc pl-[12pt]' },
        ['Consulting', 'Hosting'].map((item) =>
            text({ role: 'listitem' }, item),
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
```

| pdfmake                                                                                                                     | RentnerPDF                                                                                                                                                                      |
| --------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A string, `{ text }`                                                                                                        | `text('…')`, `text({ className }, '…')`; numbers and placeholders in an array                                                                                                   |
| Inline runs: `{ text: ['plain ', { text: 'bold', bold: true }] }`                                                           | Nest `<Text className="font-bold">bold</Text>` in a `Text` paragraph ([inline text](usage.md#inline-text))                                                                      |
| `stack`                                                                                                                     | `view()`: a block box whose children stack                                                                                                                                      |
| `columns` (`width: '*'`, `'auto'`, `120`), `columnGap`                                                                      | `view({ className: 'flex gap-[10pt]' })` with `flex-1`, no width class, `w-[120pt]`; or `grid grid-cols-[1fr_120pt]`                                                            |
| `ul`, `ol` with `start`, `type`, `markerColor`                                                                              | `view({ role: 'list', className: 'list-disc pl-6' }, [text({ role: 'listitem' }, '…')])`, `list-decimal` ([lists](usage.md#lists))                                              |
| `image` (`width`, `height`, `fit`, `cover`)                                                                                 | `image({ src })` with the `data:` URL or bytes, `w-*`, `h-*`, `object-contain`, `object-cover`; the same source is embedded once                                                |
| `svg`                                                                                                                       | `svg({ src: markup })`                                                                                                                                                          |
| `canvas` (rectangles, lines, ellipses)                                                                                      | Boxes with `border-*` and `bg-*`, or the shapes as `svg()` markup                                                                                                               |
| `qr`                                                                                                                        | `qrCode({ value, alt })` with `w-*`, `text-*` for the color and `errorCorrection` ([QR codes](usage.md#qr-codes))                                                               |
| `link`, `linkToDestination` with `id`                                                                                       | `link({ href: 'https://…' }, [...])`, `link({ href: '#terms' }, [...])` around boxes; `id` or `anchor()` as the target                                                          |
| `toc`, `tocItem`                                                                                                            | `tocEntry({ target, label })` for each entry ([tables of contents](usage.md#tables-of-contents-and-page-references)); headings (`role: 'h1'` … `'h6'`) also become bookmarks    |
| `pageReference`                                                                                                             | `pageReference({ target: 'terms' })` among the parts of a text. It is only the number; inside of `{ t: 'span', href: '#terms', text: [...] }`, it is also a link, as in pdfmake |
| `textReference`                                                                                                             | No equivalent: write the text there too, for example from the constant that also makes the heading                                                                              |
| `linkToPage`                                                                                                                | `link({ href: '#terms' }, [...])` to a node on that page; a link to a page number has no equivalent                                                                             |
| `pageBreak: 'before'` / `'after'`                                                                                           | `pageBreak()` between nodes, or `break-before-page` / `break-after-page`                                                                                                        |
| `unbreakable: true`                                                                                                         | `keep({}, [...])` or `break-inside-avoid`                                                                                                                                       |
| `headlineLevel` with a `pageBreakBefore` callback                                                                           | `keep({ withNext: true }, [...])` or `keep-with-next`                                                                                                                           |
| `absolutePosition`, `relativePosition`                                                                                      | `absolute` / `relative` with `top-*`, `left-*` (CSS positioning)                                                                                                                |
| `margin: [l, t, r, b]`, `alignment`, `bold`, `italics`, `fontSize`, `color`, `lineHeight`, `characterSpacing`, `background` | `ml-*` `mt-*` `mr-*` `mb-*`, `text-right`, `font-bold`, `italic`, `text-[9pt]`, `text-gray-500`, `leading-*`, `tracking-*`, `bg-*`                                              |
| `decoration: 'underline'`                                                                                                   | `underline`, `line-through` or `overline`; `decoration-*` sets color, style and thickness (`decoration-wavy`)                                                                   |

## Tables

<!-- not-checked: pdfmake 0.3.15 -->

```ts
const order: TDocumentDefinitions = {
    content: [
        {
            table: {
                headerRows: 1,
                widths: ['*', 'auto', 80],
                body: [
                    [
                        { text: 'Item', bold: true },
                        { text: 'Qty', bold: true },
                        { text: 'Amount', bold: true },
                    ],
                    [
                        'Consulting',
                        { text: '8', alignment: 'right' },
                        { text: '1.200,00 €', alignment: 'right' },
                    ],
                    [
                        { text: 'Travel expenses (flat rate)', colSpan: 2 },
                        {},
                        { text: '145,50 €', alignment: 'right' },
                    ],
                ],
            },
            layout: {
                hLineWidth: (index) => (index === 1 ? 1 : 0),
                vLineWidth: () => 0,
                fillColor: (index) =>
                    index > 0 && index % 2 === 0 ? '#f3f4f6' : null,
            },
        },
    ],
}
```

<!-- snippet: web/src/tests/docs/migration/pdfmake.ts#table -->

```ts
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
```

| pdfmake                                                    | RentnerPDF                                                                                                                 |
| ---------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------- |
| `widths: ['*', 'auto', 80, '25%']`                         | `columns: [{ width: '1fr' }, { width: 'auto' }, { width: 80 }, { width: '25%' }]`; also `'30mm'`, `'min-content'`          |
| `headerRows: 1`                                            | `row({ header: true })`, repeated on every page; `row({ footer: true })` for footer rows, also repeated                    |
| `colSpan`, `rowSpan` with empty placeholder cells          | `cell({ colSpan: 2 })`, `cell({ rowSpan: 2 })` without placeholders                                                        |
| `dontBreakRows`                                            | The default: rows stay whole, tables break between rows; `splitRows` splits tall rows like pdfmake without `dontBreakRows` |
| `keepWithHeaderRows`                                       | Header rows always stay with the first body row                                                                            |
| `layout` callbacks (`hLineWidth`, `fillColor`, `padding*`) | Classes: `border-b` on a row, `odd:`/`even:` row backgrounds (counted per section), `cellClassName="px-[4pt] py-[2pt]"`    |
| `layout: 'noBorders'`, `'lightHorizontalLines'`            | No borders unless a class sets them; `border-b border-gray-200` on rows                                                    |
| Long `body` arrays                                         | Data tables: `table({ data, columns })` with typed `TableColumn`s, sums, running totals and a totals row                   |

## Fonts

<!-- not-checked: pdfmake 0.3.15 -->

```ts
pdfmake.setFonts({
    Brand: {
        normal: await readFile('fonts/Brand-Regular.ttf'),
        bold: await readFile('fonts/Brand-Bold.ttf'),
        italics: await readFile('fonts/Brand-Italic.ttf'),
        bolditalics: await readFile('fonts/Brand-BoldItalic.ttf'),
    },
})
```

<!-- snippet: web/src/tests/docs/migration/pdfmake.ts#fonts -->

```ts
import { createEngine } from '@rentnerkev/pdf'

// One engine per process; the first font's family is the default family,
// and font-bold picks the bold file of that family.
const engine = await createEngine({
    fonts: [
        await readFile('fonts/Brand-Regular.ttf'),
        await readFile('fonts/Brand-Bold.ttf'),
    ],
})
```

- [`configurePdf({ fonts })`](usage.md#one-setup-for-all-renders) sets the fonts for all renders without an engine of your own. `engine.registerFont(bytes)` adds one to an engine later, for example a tenant's upload. A family's faces are separate files; `font-bold` and `italic` pick them (CSS font matching; synthetic faces only with [`fontSynthesis`](usage.md#languages-scripts-and-typography)). One variable font file serves every weight.
- Other families: `font-['Brand_Serif']` or a theme token (`--font-display: 'Brand Serif'` → `font-display`).
- Characters a font lacks fall back per character through every registered font and the bundled Noto Sans ([languages and typography](usage.md#languages-scripts-and-typography)).

## Rendering

<!-- not-checked: pdfmake 0.3.15 -->

```ts
const buffer = await pdfmake.createPdf(confirmation).getBuffer()
const stream = await pdfmake.createPdf(confirmation).getStream()
// In browsers: createPdf(definition).download('invoice.pdf'), open(), getBlob()
```

<!-- snippet: web/src/tests/docs/migration/pdfmake.ts#render -->

```ts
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
```

- `render()` from the main package needs no engine: it uses the bundled fonts, or those of [`configurePdf()`](usage.md#one-setup-for-all-renders).
- In browsers, the WebAssembly engine renders in a Web Worker. In React, `<PdfDownload document={…} fileName="invoice.pdf">` is a [download button](usage.md#pdf-files-in-the-page), and `<PdfPreview>` shows a [live preview](usage.md#live-preview). Without React, `const engine = await createWorkerEngine()` from `@rentnerkev/pdf` starts the engine, and `await engine.render(document)` returns the bytes for a `Blob`.

## Side by side: the S2 invoice

The one-page invoice of benchmark S2, with the data of the [React-PDF guide](migrating-from-react-pdf.md#side-by-side-the-s2-invoice):

<!-- snippet: web/src/tests/docs/migration/invoice.tsx#data -->

```tsx
interface Item {
    readonly position: number
    readonly description: string
    readonly quantity: number
    readonly unitPriceCents: number
}

interface Invoice {
    readonly number: string
    readonly date: string
    readonly customerNumber: string
    readonly supplier: readonly string[]
    readonly customer: readonly string[]
    readonly bank: string
    readonly items: readonly Item[]
    readonly vatPercent: number
}

const sampleInvoice: Invoice = {
    number: '2026-001',
    date: '01.12.2026',
    customerNumber: 'K-1001',
    supplier: ['Muster GmbH', 'Musterstraße 1', '12345 Musterstadt'],
    customer: [
        'Beispiel AG',
        'Erika Musterfrau',
        'Beispielweg 2',
        '54321 Beispielstadt',
    ],
    bank: 'Musterbank · IBAN DE00 0000 0000 0000 0000 00',
    items: Array.from({ length: 20 }, (_, index) => ({
        position: index + 1,
        description: `Service ${index + 1}`,
        quantity: (index % 4) + 1,
        unitPriceCents: 4_500 + ((index * 1_237) % 9_000),
    })),
    vatPercent: 19,
}
```

pdfmake:

<!-- not-checked: pdfmake 0.3.15 -->

```ts
const muted = '#6b7280'
const columns = [
    { header: 'Pos', width: '6.06%', alignment: 'right' },
    { header: 'Description', width: '48.48%', alignment: 'left' },
    { header: 'Qty', width: '9.09%', alignment: 'right' },
    { header: 'Unit price', width: '18.18%', alignment: 'right' },
    { header: 'Amount', width: '18.18%', alignment: 'right' },
] as const

// Amounts are formatted in JavaScript before they reach the document.
const money = new Intl.NumberFormat('de-DE', {
    style: 'currency',
    currency: 'EUR',
})
const euro = (cents: number): string => money.format(cents / 100)

function invoiceDocument(invoice: Invoice): TDocumentDefinitions {
    const lines = invoice.items.map((item) => ({
        ...item,
        amountCents: item.quantity * item.unitPriceCents,
    }))
    const net = lines.reduce((sum, line) => sum + line.amountCents, 0)
    const vat = Math.round((net * invoice.vatPercent) / 100)
    const totals = [
        ['Net', euro(net)],
        [`VAT ${invoice.vatPercent} %`, euro(vat)],
        ['Total', euro(net + vat)],
    ]
    const content: Content[] = [
        {
            columns: [
                { image: 'logo', width: 120 },
                {
                    alignment: 'right',
                    stack: invoice.supplier.map((line, index) => ({
                        text: line,
                        bold: index === 0,
                    })),
                },
            ],
            margin: [0, 0, 0, 28],
        },
        {
            text: invoice.supplier.join(' · '),
            fontSize: 7,
            color: muted,
            margin: [0, 0, 0, 6],
        },
        {
            columns: [
                { stack: [...invoice.customer] },
                {
                    width: 'auto',
                    stack: [
                        `Invoice date: ${invoice.date}`,
                        `Customer no.: ${invoice.customerNumber}`,
                    ],
                },
            ],
            margin: [0, 0, 0, 24],
        },
        {
            text: `Invoice ${invoice.number}`,
            fontSize: 16,
            bold: true,
            margin: [0, 0, 0, 12],
        },
        {
            table: {
                headerRows: 1,
                widths: columns.map((column) => column.width),
                body: [
                    columns.map((column) => ({
                        text: column.header,
                        alignment: column.alignment,
                        bold: true,
                    })),
                    ...lines.map((line) =>
                        [
                            String(line.position),
                            line.description,
                            String(line.quantity),
                            euro(line.unitPriceCents),
                            euro(line.amountCents),
                        ].map((text, index) => ({
                            text,
                            alignment: columns[index]?.alignment,
                        })),
                    ),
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
                        body: totals.map(([label, value], index) => {
                            const bold = index === totals.length - 1
                            return [
                                { text: label ?? '', bold },
                                { text: value ?? '', bold, alignment: 'right' },
                            ]
                        }),
                    },
                },
            ],
            margin: [0, 10, 0, 0],
        },
    ]
    return {
        info: { title: `Invoice ${invoice.number}` },
        language: 'en',
        pageSize: 'A4',
        pageMargins: [57, 42, 57, 64],
        defaultStyle: { font: 'Brand', fontSize: 9 },
        images: {
            logo: `data:image/png;base64,${logo.toString('base64')}`,
        },
        content,
        footer: (currentPage, pageCount) => ({
            columns: [
                { text: invoice.bank },
                {
                    text: `Page ${currentPage} of ${pageCount}`,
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

const pdf = await pdfmake.createPdf(invoiceDocument(sampleInvoice)).getBuffer()
```

RentnerPDF (factories):

<!-- snippet: web/src/tests/docs/migration/pdfmake.ts#invoice -->

```ts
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
```

What changed:

- Named styles and inline properties became classes; `margin` arrays became `mb-[28pt]` and friends.
- `columns` became `flex` rows; the item table is a data table whose rows stay data: cents stay integers and the column `format` writes them, zebra rows are `rowClassName: 'even:bg-gray-100'`, and the header row repeats on further pages.
- The totals are a two-column table whose `value` cells use the same format.
- The footer function became a `footer` node with `pageNumber()` and `totalPages()`; it takes its height from the content box, so the bottom padding is the distance from the footer to the page edge.
- The logo is bytes instead of a data URL; fonts and the logo are read once and the engine is reused.

## Performance notes

No numbers here: the [benchmark report](benchmarks.md) compares RentnerPDF with pdfmake in every scenario pdfmake can render. Qualitatively:

- pdfmake lays out on the calling thread; RentnerPDF's native engine renders off the event loop on its own threads, so a server keeps answering while it renders, and `renderMany()` uses every core.
- Long tables: pass rows as data (`table({ data, columns })`) instead of thousands of cell objects; they cross into the engine as compact columns.
- Reuse one engine: it keeps fonts, parsed classes, shaped text and decoded images between renders.
