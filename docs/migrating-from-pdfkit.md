# Migrating from PDFKit

How PDFKit (0.17 and later) code maps to RentnerPDF. The [usage guide](usage.md) documents everything referenced here. RentnerPDF code blocks are type-checked and rendered by `bun test` ([`web/src/tests/docs/`](../web/src/tests/docs/)). PDFKit blocks are not; they were type-checked and rendered by hand with PDFKit 0.21.0.

PDFKit draws: you move a cursor, place text and shapes at coordinates and decide where pages break. RentnerPDF lays out: you describe boxes with components and Tailwind classes, and the engine measures, wraps and paginates them. Most migrations therefore delete code (position bookkeeping, page-break checks, repeated headers) rather than translate it. For the examples, set up [RentnerPDF's JSX runtime in `tsconfig.json`](usage.md#quick-start). The factories (`document()`, `page()`, `text()`, …) build the same documents with plain TypeScript ([authoring paths](usage.md#authoring-paths)).

## Differences that change output

| Topic        | PDFKit                                                         | RentnerPDF                                                                                                          |
| ------------ | -------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------- |
| Model        | Imperative drawing on the current page; `doc.x`/`doc.y` cursor | A tree of boxes: block, flex and grid layout with real pagination                                                   |
| Page breaks  | Text flows to a new page; everything else is checked by hand   | Automatic for all content; `PageBreak`, `Keep`, `keep-with-next`, widows and orphans control them                   |
| Page numbers | `bufferPages` and a second pass over the pages                 | `<PageNumber />` and `<TotalPages />` in a `<Header>` or `<Footer>`                                                 |
| Units        | Points                                                         | Points in typed `style`; classes use CSS units: `px` = 0.75 pt, `p-4` = 1 rem = 12 pt; `p-[12pt]` for exact points  |
| Line height  | The font's line height plus `lineGap`                          | 1.5 (Tailwind's preflight); `leading-[normal]` restores the font's metrics                                          |
| Default font | Helvetica (a standard font, not embedded)                      | Noto Sans, bundled, embedded and subset; the standard 14 fonts are not used                                         |
| Assets       | Paths, buffers or data URLs                                    | `file('logo.png')`, bytes or data URLs; fetch URLs before rendering                                                 |
| Output       | A readable stream you pipe and `end()`                         | `await engine.render(document)` returns the bytes; `renderToStream()` a `ReadableStream`                            |
| Rendering    | JavaScript on the calling thread                               | Rust engine: native off the event loop on its own threads, or WebAssembly ([compatibility](usage.md#compatibility)) |

## Text and pages

<!-- not-checked: PDFKit 0.21.0 -->

```ts
import { createWriteStream } from 'node:fs'
import PDFDocument from 'pdfkit'

const doc = new PDFDocument({
    size: 'A4',
    margin: 57,
    info: { Title: 'Letter', Author: 'Muster GmbH' },
    lang: 'en',
})
doc.pipe(createWriteStream('letter.pdf'))
doc.registerFont('Brand', 'fonts/Brand-Regular.ttf')
doc.registerFont('Brand-Bold', 'fonts/Brand-Bold.ttf')

doc.font('Brand-Bold').fontSize(16).text('Dear Ms Musterfrau,')
doc.moveDown(0.5)
doc.font('Brand')
    .fontSize(10)
    .fillColor('#374151')
    .text(longText, { align: 'justify', lineGap: 2 })
doc.text('Muster GmbH', 57, 760, { width: 481, align: 'right' })
doc.end()
```

<!-- snippet: web/src/tests/docs/migration/pdfkit.tsx#letter -->

```tsx
import { Document, Footer, Page, Text } from '@rentnerkev/pdf'

// No coordinates and no cursor: boxes stack, and the footer repeats on
// every page inside the page padding.
const letter = (
    <Document title="Letter" author="Muster GmbH" lang="en">
        <Page size="A4" className="p-[57pt]">
            <Text className="text-[16pt] font-bold">Dear Ms Musterfrau,</Text>
            <Text className="mt-[8pt] text-justify text-[10pt] leading-[1.4] text-gray-700">
                {longText}
            </Text>
            <Footer className="text-right">
                <Text>Muster GmbH</Text>
            </Footer>
        </Page>
    </Document>
)
```

[`configurePdf({ fonts })`](usage.md#one-setup-for-all-renders) sets the fonts for all renders, `createEngine({ fonts })` for an engine of your own (see the [statement](#side-by-side-a-multi-page-statement) below), and `font-bold` picks the bold file of the family.

| PDFKit                                                                       | RentnerPDF                                                                                                                                         |
| ---------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------- |
| `new PDFDocument({ size, layout, margins })`                                 | `<Page size="A4" orientation="landscape" className="p-[57pt]">`; another `<Page>` element for another size or orientation                          |
| `info` (`Title`, `Author`, `Subject`, `Keywords`, `Creator`), `lang`         | `Document` props `title`, `author`, `subject`, `keywords` (`string[]`), `creator`, `lang`; the producer is always RentnerPDF                       |
| `doc.addPage()`                                                              | Not needed: content flows onto new pages; `<PageBreak />` or `break-before-page` forces a break                                                    |
| `doc.x`, `doc.y`, `moveDown()`, `text(s, x, y)`                              | Margins, padding and gaps (`mt-[8pt]`, `gap-4`); `absolute` with `top-*`/`left-*` where a box needs a fixed position                               |
| `heightOfString()`, `widthOfString()`, page-break checks                     | Not needed: the engine measures and paginates; `renderDetailed()` explains every break it made                                                     |
| `registerFont(name, file)`, `font(name)`                                     | `configurePdf({ fonts: ['fonts/Brand.ttf'] })` once, `engine.registerFont(bytes)` later; `font-bold`, `italic`, `font-['Brand_Serif']` pick a face |
| `fontSize()`, `fillColor()`                                                  | `text-[10pt]`, `text-gray-700`                                                                                                                     |
| `text(s, { align, lineGap, paragraphGap, characterSpacing })`                | `text-right`, `text-justify`, `leading-*`, `mb-*`, `tracking-*`; `hyphens-auto` hyphenates with the text's `lang`                                  |
| `text(s, { continued: true })`, `link` or `underline` on part of a paragraph | Use nested `Text` and `Link` inside one paragraph ([inline text](usage.md#inline-text))                                                            |
| `text(s, { columns, columnGap })`                                            | `columns-2 gap-[18pt]`; the columns go on on the next page and are balanced at the end ([columns](usage.md#columns))                               |
| `text(s, { height, ellipsis })`                                              | `truncate` for one line, `line-clamp-3` for more ([truncated text](usage.md#truncated-text))                                                       |
| `list(items, { listType, bulletRadius })`                                    | `<List>` with `<ListItem>`, `<List ordered>`, `className="list-[lower-alpha]"` ([lists](usage.md#lists))                                           |

## Graphics

<!-- not-checked: PDFKit 0.21.0 -->

```ts
doc.rect(57, 120, 481, 40).fill('#f3f4f6')
doc.moveTo(57, 170).lineTo(538, 170).lineWidth(0.5).stroke('#9ca3af')
doc.circle(77, 200, 18).fill('#0f766e')
doc.path('M 97 180 L 137 220 L 177 180 Z').fill('#115e59')
```

<!-- snippet: web/src/tests/docs/migration/pdfkit.tsx#graphics -->

```tsx
import { Svg, View } from '@rentnerkev/pdf'

const mark = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 40">
    <circle cx="20" cy="20" r="18" fill="#0f766e" />
    <path d="M 40 0 L 80 40 L 120 0 Z" fill="#115e59" />
</svg>`

const graphics = (
    <Page size="A4" className="p-[57pt]">
        {/* rect().fill() → a box with a background */}
        <View className="h-[40pt] bg-gray-100" />
        {/* moveTo().lineTo().stroke() → a border */}
        <View className="mt-[10pt] border-b-[0.5pt] border-gray-400" />
        {/* circle() and path() → SVG markup */}
        <Svg src={mark} alt="Logo mark" className="mt-[10pt] w-[120pt]" />
    </Page>
)
```

| PDFKit                                                           | RentnerPDF                                                                                                                                                |
| ---------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `rect().fill()`, lines with `stroke()`                           | Boxes with `bg-*` and `border-*` (`border-b-[0.5pt]`), `rounded-*`, `border-dashed` and `border-dotted`                                                   |
| `circle()`, `ellipse()`, `polygon()`, `path(svgPath)`            | `<Svg>` markup                                                                                                                                            |
| `linearGradient()`, `radialGradient()`                           | `bg-linear-*`, `bg-radial-*` and `bg-conic-*` behind boxes; gradients inside `<Svg>` markup                                                               |
| Tiling patterns                                                  | SVG markup as the [`background`](usage.md#images-behind-boxes) of a box                                                                                   |
| `rotate()`, `scale()`, `translate()`, `save()`/`restore()`       | `rotate-*`, `scale-*`, `translate-*` and `skew-*` on boxes, with `origin-*`; transforms inside `<Svg>` markup                                             |
| `opacity()`, `fillOpacity()`                                     | `opacity-*` for a whole box, color alpha (`bg-black/10`, `text-gray-900/80`) for one color                                                                |
| `image(src, x, y, { width, height, fit, cover, align, valign })` | `<Image src={file('logo.png')}>` or its bytes with `w-*`, `h-*`, `object-contain`, `object-cover`, `object-*` positions; the same buffer is embedded once |

## Links, outline, attachments and standards

| PDFKit                                                       | RentnerPDF                                                                                                                                                                                                                                                                                                     |
| ------------------------------------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `link(x, y, w, h, url)`, `text(s, { link })`                 | `<Link href="https://…">` around boxes (also `mailto:`, `tel:`)                                                                                                                                                                                                                                                |
| `addNamedDestination()`, `goTo()`                            | `id` on any node or `<Anchor id>`, and `<Link href="#id">`                                                                                                                                                                                                                                                     |
| `doc.outline.addItem()`                                      | Headings (`role="h1"` … `"h6"`) become bookmarks; `bookmark` adds, renames or removes one                                                                                                                                                                                                                      |
| `bufferPages`, `switchToPage()`, the `pageAdded` event       | `<Header>`/`<Footer>` with `<PageNumber />`, `<TotalPages />`, `<Marker />`; `on="first"`, `"odd"`, `"even"` or `"last"` limits them to those pages                                                                                                                                                            |
| `doc.table()`                                                | `Table`/`Row`/`Cell` or `<Table data columns>`: repeated header rows, sums, running totals ([tables](usage.md#tables))                                                                                                                                                                                         |
| `file(src, { name, type, description })`                     | `Document attachments` with `mimeType`, `description` and `relationship` ([attachments](usage.md#pdfa-and-attachments))                                                                                                                                                                                        |
| `subset: 'PDF/A-3b'`, `pdfVersion`                           | `standard="pdf-a-3b"` (PDF/A-1 to PDF/A-4, for example `2b` or `4f`), checked while writing: `STANDARD_VIOLATION` instead of a non-conforming file                                                                                                                                                             |
| `tagged`, `struct()`, `markContent()`, `displayTitle`        | `tagged` or `standard="pdf-ua-1"`: the structure tree comes from roles and `alt`; nothing is marked by hand ([accessibility](usage.md#accessibility))                                                                                                                                                          |
| `userPassword`, `ownerPassword`, `permissions`               | `encryption: { userPassword, ownerPassword, permissions }` of `render()`, always with AES-256. What `permissions` does not name is allowed, while PDFKit forbids it. Only `assemble` follows `modify`, and `fillForms` follows `annotate`, unless you set them ([password](usage.md#password-and-permissions)) |
| AcroForm fields (`initForm()`, `formText()`)                 | `<TextField>`, `<CheckboxField>`, `<RadioField>`, `<SelectField>`, `<ListField>` and `<ButtonField>` in the layout, or `Document.formFields` with a `rect` ([form fields](usage.md#form-fields)). Scripts are not supported                                                                                    |
| `note()`                                                     | `<Note>` in a text, or in a box for its top right corner ([notes](usage.md#notes))                                                                                                                                                                                                                             |
| Other annotations (`highlight()`, `underline()`, `strike()`) | Not supported                                                                                                                                                                                                                                                                                                  |

## Side by side: a multi-page statement

A statement with a logo, a heading and a 120-row table with zebra rows over three pages, with "Page x of y" in the footer. Both versions use this data:

<!-- snippet: web/src/tests/docs/migration/pdfkit.tsx#data -->

```tsx
interface Booking {
    readonly text: string
    readonly cents: number
}

const bookings: Booking[] = Array.from({ length: 120 }, (_, index) => ({
    text: `Booking ${index + 1}`,
    cents: 1_000 + ((index * 7_919) % 90_000),
}))
```

PDFKit:

<!-- not-checked: PDFKit 0.21.0 -->

```ts
const money = new Intl.NumberFormat('de-DE', {
    style: 'currency',
    currency: 'EUR',
})
const euro = (cents: number): string => money.format(cents / 100)

const doc = new PDFDocument({
    size: 'A4',
    margin: 57,
    bufferPages: true, // keeps the pages for "Page x of y" at the end
    info: { Title: 'Statement 2026-11' },
    lang: 'en',
})
doc.pipe(createWriteStream('statement.pdf'))
doc.registerFont('Brand', 'fonts/Brand-Regular.ttf')
doc.registerFont('Brand-Bold', 'fonts/Brand-Bold.ttf')

doc.image('logo.png', { width: 120 })
doc.moveDown()
doc.font('Brand-Bold').fontSize(16).text('Statement 2026-11')
doc.font('Brand')
    .fontSize(9)
    .fillColor('#6b7280')
    .text('Muster GmbH · Musterstraße 1 · 12345 Musterstadt')
doc.moveDown()

// Every row is placed by hand: column positions, row height, zebra
// background, the page break and the repeated header row.
const left = doc.page.margins.left
const width = doc.page.width - left - doc.page.margins.right
const rowHeight = 16
const drawRow = (cells: [string, string], y: number, header = false) => {
    doc.font(header ? 'Brand-Bold' : 'Brand').fillColor('#111827')
    doc.text(cells[0], left + 4, y + 3, { width: width - 128 })
    doc.text(cells[1], left + width - 124, y + 3, {
        width: 120,
        align: 'right',
    })
}
let y = doc.y
drawRow(['Booking', 'Amount'], y, true)
for (const [index, booking] of bookings.entries()) {
    y += rowHeight
    if (y + rowHeight > doc.page.height - doc.page.margins.bottom) {
        doc.addPage()
        y = doc.page.margins.top
        drawRow(['Booking', 'Amount'], y, true)
        y += rowHeight
    }
    if (index % 2 === 1) doc.rect(left, y, width, rowHeight).fill('#f3f4f6')
    drawRow([booking.text, euro(booking.cents)], y)
}

// Page numbers once the page count is known. Text below the bottom
// margin would start a new page, so the margin is lifted for it.
const range = doc.bufferedPageRange()
for (let page = range.start; page < range.start + range.count; page++) {
    doc.switchToPage(page)
    const bottom = doc.page.margins.bottom
    doc.page.margins.bottom = 0
    doc.font('Brand')
        .fontSize(7)
        .fillColor('#6b7280')
        .text(
            `Page ${page + 1} of ${range.count}`,
            left,
            doc.page.height - 40,
            {
                width,
                align: 'right',
            },
        )
    doc.page.margins.bottom = bottom
}
doc.end()
```

RentnerPDF:

<!-- snippet: web/src/tests/docs/migration/pdfkit.tsx#statement -->

```tsx
import { writeFile } from 'node:fs/promises'
import {
    createEngine,
    file,
    Image,
    numberFormat,
    PageNumber,
    Table,
    TotalPages,
    type TableColumn,
} from '@rentnerkev/pdf'

const engine = await createEngine({
    fonts: ['fonts/Brand-Regular.ttf', 'fonts/Brand-Bold.ttf'],
})

// Amounts stay integer cents; the engine writes them with the format.
const columns = [
    { key: 'text', header: 'Booking', width: '1fr' },
    {
        key: 'cents',
        header: 'Amount',
        width: 120,
        align: 'right',
        format: numberFormat('de-DE', 'EUR'),
    },
] satisfies TableColumn<Booking>[]

// The table breaks between rows and repeats its header row on every page;
// the footer knows the page count.
const statement = (
    <Document title="Statement 2026-11" lang="en">
        <Page size="A4" className="p-[57pt] text-[9pt] leading-[normal]">
            <Image src={file('logo.png')} alt="Logo" className="w-[120pt]" />
            <Text role="h1" className="mt-[12pt] text-[16pt] font-bold">
                Statement 2026-11
            </Text>
            <Text className="mb-[12pt] text-gray-500">
                Muster GmbH · Musterstraße 1 · 12345 Musterstadt
            </Text>
            <Table
                data={bookings}
                columns={columns}
                cellClassName="px-[4pt] py-[2pt]"
                headerClassName="font-bold"
                rowClassName="even:bg-gray-100"
            />
            <Footer className="text-right text-[7pt] text-gray-500">
                <Text>
                    Page <PageNumber /> of <TotalPages />
                </Text>
            </Footer>
        </Page>
    </Document>
)

const pdf = await engine.render(statement)
await writeFile('statement.pdf', pdf)
```

What changed:

- The cursor, the column positions, the row height and the page-break check are gone: the table sizes its columns (`1fr` and 120 pt), breaks between rows and repeats its header row.
- Zebra rows are `rowClassName="even:bg-gray-100"` instead of rectangles drawn before the text.
- "Page x of y" needs no buffered pages and no second pass: the footer's placeholders are filled after pagination.
- Amounts stay integer cents; the column `format` writes them.
- The engine reads the fonts once and is reused for every document; `file()` reads the logo for each one.

## Performance notes

There is no PDFKit benchmark yet; the [benchmark report](benchmarks.md) compares RentnerPDF with React-PDF and pdfmake. Qualitatively:

- PDFKit runs on the calling thread; RentnerPDF's native engine renders off the event loop on its own threads, and `renderMany()` renders a batch on every core with bounded memory.
- Layout work you did in JavaScript (measuring strings, placing rows) moves into the engine; long tables belong in `<Table data columns>`, whose rows cross into the engine as compact columns.
- Reuse one engine per process: it keeps fonts, parsed classes, shaped text and decoded images between renders.
