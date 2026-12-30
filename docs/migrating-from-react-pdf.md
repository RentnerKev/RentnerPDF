# Migrating from React-PDF

How `@react-pdf/renderer` (4.9) concepts map to RentnerPDF. The [usage guide](usage.md) documents everything referenced here. RentnerPDF code blocks are type-checked and rendered by `bun test` ([`web/src/tests/docs/`](../web/src/tests/docs/)). React-PDF blocks are not; the S2 invoice at the end was type-checked and rendered by hand with React-PDF 4.9.2.

React projects keep React: import the components from `@rentnerkev/pdf/react` and render with `renderToPdf`. Hooks, context, `use()` and Suspense work as before. Services without React can use the same components with RentnerPDF's own JSX runtime.

## Differences that change output

| Topic             | React-PDF                                     | RentnerPDF                                                                                                                                    |
| ----------------- | --------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------- |
| Layout of `View`  | Flex column by default (Yoga)                 | Block box, children stack like `display: block`; `flex` lays out a row (`flexDirection: 'row'` → `flex`, column → `flex flex-col` or nothing) |
| Numbers in styles | Points                                        | Points in typed `style`; Tailwind classes use CSS units: `px` = 0.75 pt, `p-4` = 1 rem = 12 pt; `p-[12pt]` for exact points                   |
| Line height       | The font's own line height                    | 1.5 (Tailwind's preflight); `leading-[normal]` restores the font's metrics                                                                    |
| Default font      | Helvetica (standard font, not embedded)       | Noto Sans, embedded and subset                                                                                                                |
| Hyphenation       | English hyphenation by default                | Off unless `hyphens-auto` is set; it uses the patterns of the text's `lang` (German, English, Spanish, French, Italian)                       |
| Assets            | `src` paths and URLs, fetched while rendering | `file('logo.png')`, bytes or data URLs; fetch URLs before rendering                                                                           |
| Money             | Formatted strings                             | Formatted strings work; tables can also take integer cents and a `format`                                                                     |

## Components

| React-PDF                                                                                            | RentnerPDF                                                                                                                                                                                                                                                                                                         |
| ---------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `Document` (`title`, `author`, `subject`, `keywords: string`, `creator`, `language`, `creationDate`) | `Document` (`keywords: string[]`, `lang` instead of `language`); the producer is always RentnerPDF                                                                                                                                                                                                                 |
| `modificationDate`, `pageMode`, `pageLayout` of `Document`                                           | `modificationDate` and [`initialView`](usage.md#how-the-pdf-opens), whose `sidebar`, `layout` and `scroll` replace the names of the PDF format: `pageMode="useOutlines"` is `sidebar: 'outline'`, `pageLayout="twoColumnRight"` is `layout: 'spread-after-cover'`. The page, the zoom and the print dialog are new |
| `Page` (`size`, `orientation`, `style`, `wrap`)                                                      | `Page` (`size`, `orientation`, `className`/`style`); pages always wrap                                                                                                                                                                                                                                             |
| `View`, `Text`                                                                                       | `View`, `Text`                                                                                                                                                                                                                                                                                                     |
| Nested `<Text>` for inline styles or links                                                           | Nest styled `Text` or `Link` in a `Text` paragraph ([inline text](usage.md#inline-text))                                                                                                                                                                                                                           |
| `Image` (`src`: URL, path, `{ data, format }`, function)                                             | `Image` with `src={file('logo.png')}` or bytes (PNG, JPEG, GIF, WebP)                                                                                                                                                                                                                                              |
| `ImageBackground`                                                                                    | [`background`](usage.md#images-behind-boxes) of a `View` with `bg-cover`, `bg-center` and so on                                                                                                                                                                                                                    |
| `Svg` with `Path`, `Rect`, `Circle`, `G`, …                                                          | `Svg` with `src` markup (a string, `file('logo.svg')` or `.svg` bytes)                                                                                                                                                                                                                                             |
| `Link` (`src`/`href`, `#id`)                                                                         | `Link` accepts `src` or `href` and wraps boxes or flows inline. Use `id` or `Anchor` as targets.                                                                                                                                                                                                                   |
| `Note`                                                                                               | `Note`, in a `Text` next to its words or in a box in its corner. It takes no space, and also has a `title`, `color` and `date` ([notes](usage.md#notes))                                                                                                                                                           |
| `bookmark` prop                                                                                      | `Text role="h1"` … `"h6"` are bookmarks automatically; `bookmark` adds, renames or removes                                                                                                                                                                                                                         |
| Tables built from `View` rows                                                                        | `Table`/`Row`/`Cell` or `<Table data columns>` with repeated headers and running totals                                                                                                                                                                                                                            |
| `Page layout` (experimental page chrome)                                                             | `Header`/`Footer`, also with `on="first"`, `"odd"`, `"even"` or `"last"`                                                                                                                                                                                                                                           |

## Styles

`StyleSheet.create` and style arrays become `className` strings: Tailwind CSS v4 utilities, combined with `clsx` or `cn()`. Typed `style` remains for computed values and wins over classes, like inline styles.

<!-- not-checked: React-PDF 4.9.2 -->

```tsx
const styles = StyleSheet.create({
    row: { flexDirection: 'row', paddingVertical: 3 },
    zebra: { backgroundColor: '#f3f4f6' },
})

<View style={zebra ? [styles.row, styles.zebra] : styles.row}>{children}</View>
```

<!-- snippet: web/src/tests/docs/migration/mapping.tsx#styles -->

```tsx
import type { ReactNode } from 'react'
import { clsx } from 'clsx'
import { Text, View } from '@rentnerkev/pdf/react'

function Row({ zebra, children }: { zebra: boolean; children: ReactNode }) {
    return (
        <View className={clsx('flex py-[3pt]', zebra && 'bg-gray-100')}>
            {children}
        </View>
    )
}

const header = (
    <View className="mb-[28pt] flex justify-between">
        <Text className="font-bold">Muster GmbH</Text>
        <Text style={{ fontSize: 7, color: '#6b7280' }}>Invoice 2026-001</Text>
    </View>
)
```

- `@media` queries in React-PDF styles have no equivalent: responsive variants (`md:`) never match on paper.
- `debug` of a component becomes `debugLayout` of the `Document`, a render or `configurePdf()`, which shows [the boxes of the whole document](usage.md#see-the-boxes-of-the-layout) with their padding and margin. `renderDetailed()` also returns warnings for classes and wrap diagnostics for page breaks ([usage](usage.md#errors-warnings-and-diagnostics)).

## Fonts

`Font.register` becomes [`configurePdf({ fonts })`](usage.md#one-setup-for-all-renders), which applies to all renders, or `createEngine({ fonts })` for an engine of its own. `engine.registerFont(font)` adds one later. `fonts` takes paths, URLs, bytes and data URLs; `registerFont()` only the last two. A family's weights and styles are separate files; `font-bold` and `italic` pick them.

<!-- not-checked: React-PDF 4.9.2 -->

```tsx
Font.register({
    family: 'Brand',
    fonts: [
        { src: 'fonts/Brand-Regular.ttf' },
        { src: 'fonts/Brand-Bold.ttf', fontWeight: 'bold' },
    ],
})
```

<!-- snippet: web/src/tests/docs/migration/mapping.tsx#fonts -->

```tsx
import { createEngine } from '@rentnerkev/pdf'

// One engine per process; the first font's family is the default family.
const engine = await createEngine({
    fonts: [
        'fonts/Brand-Regular.ttf',
        'fonts/Brand-Bold.ttf', // font-bold picks it
    ],
})
```

- Other families: a theme token (`--font-display: 'Brand Serif'` → `font-display`) or `font-['Brand_Serif']`.
- `Font.registerHyphenationCallback` → `hyphens-auto` with `lang` on the document or the node; soft hyphens (`­`) always work. A callback of your own has no equivalent ([hyphenation](usage.md#hyphenation-and-justification)).
- `Font.registerEmojiSource` (emoji images from a CDN) → an emoji font (COLR or CBDT) in `fonts`; emoji fall back to it per character and stay vector glyphs ([fonts and fallback](usage.md#fonts-and-fallback)).
- Characters a font lacks fall back per character through every registered font; scripts such as Arabic, Hebrew, Devanagari and Thai are shaped with their script and `lang`.

## Headers, footers and page numbers

`fixed` elements and `render` props become page regions and placeholders. They are laid out once per page in Rust; no JavaScript runs per page.

<!-- not-checked: React-PDF 4.9.2 -->

```tsx
<Page size="A4" style={styles.page}>
    <Text fixed style={styles.header}>
        Muster GmbH
    </Text>
    {content}
    <Text
        fixed
        style={styles.footer}
        render={({ pageNumber, totalPages }) =>
            `Page ${pageNumber} of ${totalPages}`
        }
    />
</Page>
```

<!-- snippet: web/src/tests/docs/migration/mapping.tsx#page-numbers -->

```tsx
import {
    Footer,
    Header,
    Page,
    PageNumber,
    TotalPages,
} from '@rentnerkev/pdf/react'

const page = (
    <Page size="A4" className="px-[57pt] pt-[42pt] pb-[28pt] text-[9pt]">
        <Header className="text-right text-[7pt]">
            <Text>Muster GmbH</Text>
        </Header>
        {header}
        <Row zebra={false}>
            <Text>First row</Text>
        </Row>
        <Row zebra>
            <Text>Second row</Text>
        </Row>
        <Footer className="text-center text-[7pt]">
            <Text>
                Page <PageNumber /> of <TotalPages />
            </Text>
        </Footer>
    </Page>
)
```

- `<Header>` and `<Footer>` take space from the content box, so no `position: absolute` and no extra page padding is needed.
- `on="first"`, `"odd"`, `"even"` and `"last"` replace conditional `render` functions (`<Header on="first" />` for no header on the first page); `numbering` restarts or restyles numbers; `<TotalPages scope="section" />` counts a section; `<Marker>` shows running values such as the current chapter.
- `subPageNumber`/`subPageTotalPages` count the pages of one `Page` element: give it `numbering={{ start: 1 }}` and use `<PageNumber />` and `<TotalPages scope="section" />`.

## Page breaks

<!-- snippet: web/src/tests/docs/migration/mapping.tsx#breaks -->

```tsx
import { Keep, PageBreak } from '@rentnerkev/pdf/react'

const flow = (
    <Page size="A4" className="p-page">
        <Text>{longText}</Text>
        {/* break → a page break before the next element */}
        <PageBreak />
        {/* minPresenceAhead → keep a heading with what follows */}
        <Text className="keep-with-next text-lg font-bold">Terms</Text>
        {/* wrap={false} → keep the block on one page */}
        <Keep>
            <Text>Payable within 14 days.</Text>
            <Text>Muster GmbH · Musterstraße 1 · 12345 Musterstadt</Text>
        </Keep>
        {/* orphans / widows props → classes */}
        <Text className="orphans-3 widows-3">{longText}</Text>
    </Page>
)
```

| React-PDF                 | RentnerPDF                                                 |
| ------------------------- | ---------------------------------------------------------- |
| `break`                   | `<PageBreak />` before the element, or `break-before-page` |
| `wrap={false}`            | `<Keep>`, `break-inside-avoid`                             |
| `minPresenceAhead`        | `<Keep withNext>`, `keep-with-next`                        |
| `orphans`, `widows` props | `orphans-*`, `widows-*` classes                            |
| `Page wrap={false}`       | No equivalent: content always flows onto further pages     |

## Rendering

<!-- not-checked: React-PDF 4.9.2 -->

```tsx
const buffer = await renderToBuffer(<Invoice />)
await renderToFile(<Invoice />, 'invoice.pdf')
const stream = await renderToStream(<Invoice />)
const blob = await pdf(<Invoice />).toBlob()
```

<!-- snippet: web/src/tests/docs/migration/mapping.tsx#render -->

```tsx
import { writeFile } from 'node:fs/promises'
import { Document, pdfResponse, renderToPdf } from '@rentnerkev/pdf/react'

const doc = (
    <Document title="Invoice 2026-001">
        {page}
        {flow}
    </Document>
)

// renderToBuffer → a Uint8Array
const pdf = await renderToPdf(doc, { engine })

// renderToFile → write the bytes yourself
await writeFile('invoice-2026-001.pdf', pdf)

// renderToStream / pdf().toBlob() → wrap the bytes
const response = pdfResponse(pdf, { filename: 'invoice-2026-001.pdf' })
const blob = new Blob([pdf], { type: 'application/pdf' })
```

- Without React, `render()` or `engine.render()` from `@rentnerkev/pdf` return the same bytes.
- In a route handler, `pdfResponse(request, doc, { engine, filename })` renders and answers in one call ([responses](usage.md#pdf-responses)). `engine.renderToStream()` (own JSX runtime and factories) returns a `ReadableStream`; on the React path, wrap the bytes as above. Both write the whole PDF before the first chunk ([streams](usage.md#streams)).
- In the browser, see [Browser preview](#browser-preview) below.

## Browser preview

React-PDF renders in the page. RentnerPDF renders in the browser with the WebAssembly engine in a Web Worker, so typing in a form never blocks the page ([browser preview](usage.md#browser-preview)). These helpers are [experimental](usage.md#experimental-apis) until v1.6.0.

| React-PDF                         | RentnerPDF                                                                                                                                                                                                                                 |
| --------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `PDFViewer`                       | `<PdfPreview document={<Invoice … />} toolbar />` from `@rentnerkev/pdf/react` shows the pages and follows every edit ([live preview](usage.md#live-preview)). For the browser's own viewer, show the `url` of `usePdf()` in an `<iframe>` |
| `usePDF`, `BlobProvider`          | `usePdf(<Invoice … />)`: `state.status`, `state.pdf`, `state.url`, `state.pageCount`, `state.warnings`, `state.error`                                                                                                                      |
| `PDFDownloadLink`                 | `<PdfDownload document={<Invoice … />} fileName="invoice.pdf">` from `@rentnerkev/pdf/react`: a button that renders on the click, with `fallback` and `error` ([download button](usage.md#pdf-files-in-the-page))                          |
| `pdf(<Doc />).toBlob()` in a page | `createWorkerEngine()` from `@rentnerkev/pdf`, then `new Blob([await engine.render(doc)])`                                                                                                                                                 |

- `usePdf()` renders after the document stayed unchanged for `debounceMs` (200) and keeps the previous PDF while a newer one renders. The live preview has no delay.
- `<PdfPreview>`, `usePdf()` and `<PdfDownload>` take your components as they are, with hooks and context. `createWorkerEngine()` takes documents of the own JSX runtime and of the factories. A preview can also get its pages from a route with `previewResponse()`. In Vite, `rentnerPdf()` from `@rentnerkev/pdf/vite` serves the WebAssembly engine and the fonts; Next.js needs nothing, and other bundlers need copies ([browser assets](usage.md#browser-assets)).

## Standards, accessibility and languages

| Need                          | RentnerPDF                                                                                                                                                    |
| ----------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `language`                    | `lang` on `Document`, and on any node for text in another language                                                                                            |
| `pdfVersion`, PDF/A           | `standard="pdf-a-3b"` (also `2b`, `2u`, `3u`) with `creationDate`; checked while writing ([PDF/A](usage.md#pdfa-and-attachments))                             |
| Embedded files, e-invoices    | `attachments` on `Document`; `facturX` for ZUGFeRD/Factur-X ([recipe](recipes/zugferd.md))                                                                    |
| Tagged PDF, screen readers    | `tagged` or `standard="pdf-ua-1"`; roles (`h1`–`h6`, `list`, `figure`, …) and `alt` build the structure ([accessibility](usage.md#accessibility))             |
| Right-to-left text            | `dir="rtl"` on `Document`, `View`, `Text`, `Table` or `Cell`; `text-start`, `ps-*` and the `rtl:` variant follow it ([right-to-left](usage.md#right-to-left)) |
| Justified text without rivers | `text-justify` with `hyphens-auto`; `text-pretty` breaks whole paragraphs, `text-balance` balances headings                                                   |

## Form fields

| React-PDF   | RentnerPDF                                                                                             |
| ----------- | ------------------------------------------------------------------------------------------------------ |
| `TextInput` | `<TextField name label value>`, with `multiline`, `password` and `maxLength`; `text-right` for `align` |
| `Checkbox`  | `<CheckboxField name label checked>`, and `<RadioField options>` for a group of choices                |
| `Select`    | `<SelectField name label options value>`: `options` for `select`, `editable` for `edit`                |
| `List`      | `<ListField name label options values>`: `options` for `select`, `multiple` for `multiSelect`          |
| `FieldSet`  | Not needed: every field has a `name` of its own                                                        |

Every field draws its `label`, so it needs no `Text` of its own; `hideLabel` leaves it out. `className` styles the field, `classNames` the label and the box around both. [Form fields](usage.md#form-fields)

## No equivalent yet

| React-PDF                      | Status                                                                                                                                                               |
| ------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `Canvas` (`paint` callback)    | No callback: draw with `Svg` markup                                                                                                                                  |
| A custom `hyphenationCallback` | No callback: `hyphens-auto` uses embedded patterns per language, and [`hyphenation`](usage.md#hyphenation-and-justification) on the `Document` takes your exceptions |

## Side by side: the S2 invoice

The one-page invoice of benchmark S2 ([`benchmarks/`](../benchmarks/README.md)): logo, address block, a 20-row item table with zebra rows, totals and a footer with page numbers. Both versions use this data:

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

React-PDF:

<!-- not-checked: React-PDF 4.9.2 -->

```tsx
import {
    Document,
    Font,
    Image,
    Page,
    renderToBuffer,
    StyleSheet,
    Text,
    View,
} from '@react-pdf/renderer'

Font.register({
    family: 'Brand',
    fonts: [
        { src: 'fonts/Brand-Regular.ttf' },
        { src: 'fonts/Brand-Bold.ttf', fontWeight: 'bold' },
    ],
})

const styles = StyleSheet.create({
    page: {
        fontFamily: 'Brand',
        fontSize: 9,
        paddingTop: 42,
        paddingHorizontal: 57,
        paddingBottom: 64,
    },
    header: {
        flexDirection: 'row',
        justifyContent: 'space-between',
        marginBottom: 28,
    },
    bold: { fontWeight: 'bold' },
    senderLine: { fontSize: 7, color: '#6b7280', marginBottom: 6 },
    addressRow: {
        flexDirection: 'row',
        justifyContent: 'space-between',
        marginBottom: 24,
    },
    title: { fontSize: 16, fontWeight: 'bold', marginBottom: 12 },
    tableHeader: {
        flexDirection: 'row',
        borderBottomWidth: 1,
        borderBottomColor: '#111827',
        fontWeight: 'bold',
    },
    row: { flexDirection: 'row' },
    zebra: { backgroundColor: '#f3f4f6' },
    cell: { padding: 3 },
    totals: { marginTop: 10, marginLeft: 'auto', width: 200 },
    totalRow: {
        flexDirection: 'row',
        justifyContent: 'space-between',
        paddingVertical: 2,
    },
    footer: {
        position: 'absolute',
        bottom: 28,
        left: 57,
        right: 57,
        flexDirection: 'row',
        justifyContent: 'space-between',
        fontSize: 7,
        color: '#6b7280',
    },
})

const columns = [
    { header: 'Pos', flex: 1, textAlign: 'right' },
    { header: 'Description', flex: 8, textAlign: 'left' },
    { header: 'Qty', flex: 1.5, textAlign: 'right' },
    { header: 'Unit price', flex: 3, textAlign: 'right' },
    { header: 'Amount', flex: 3, textAlign: 'right' },
] as const

// Amounts are formatted in JavaScript before they reach the document.
const money = new Intl.NumberFormat('de-DE', {
    style: 'currency',
    currency: 'EUR',
})
const euro = (cents: number): string => money.format(cents / 100)

function Cells({ values }: { values: readonly string[] }) {
    return columns.map((column, index) => (
        <Text
            key={column.header}
            style={[
                styles.cell,
                { flex: column.flex, textAlign: column.textAlign },
            ]}
        >
            {values[index]}
        </Text>
    ))
}

function InvoiceDocument({ invoice }: { invoice: Invoice }) {
    const lines = invoice.items.map((item) => ({
        ...item,
        amountCents: item.quantity * item.unitPriceCents,
    }))
    const net = lines.reduce((sum, line) => sum + line.amountCents, 0)
    const vat = Math.round((net * invoice.vatPercent) / 100)
    return (
        <Document title={`Invoice ${invoice.number}`} language="en">
            <Page size="A4" style={styles.page}>
                <View style={styles.header}>
                    <Image src="logo.png" style={{ width: 120 }} />
                    <View style={{ textAlign: 'right' }}>
                        {invoice.supplier.map((line, index) => (
                            <Text
                                key={line}
                                style={index === 0 ? styles.bold : {}}
                            >
                                {line}
                            </Text>
                        ))}
                    </View>
                </View>
                <Text style={styles.senderLine}>
                    {invoice.supplier.join(' · ')}
                </Text>
                <View style={styles.addressRow}>
                    <View>
                        {invoice.customer.map((line) => (
                            <Text key={line}>{line}</Text>
                        ))}
                    </View>
                    <View>
                        <Text>Invoice date: {invoice.date}</Text>
                        <Text>Customer no.: {invoice.customerNumber}</Text>
                    </View>
                </View>
                <Text style={styles.title}>Invoice {invoice.number}</Text>
                <View style={styles.tableHeader}>
                    <Cells values={columns.map((column) => column.header)} />
                </View>
                {lines.map((line, index) => (
                    <View
                        key={line.position}
                        wrap={false}
                        style={
                            index % 2 === 1
                                ? [styles.row, styles.zebra]
                                : styles.row
                        }
                    >
                        <Cells
                            values={[
                                String(line.position),
                                line.description,
                                String(line.quantity),
                                euro(line.unitPriceCents),
                                euro(line.amountCents),
                            ]}
                        />
                    </View>
                ))}
                <View style={styles.totals}>
                    <View style={styles.totalRow}>
                        <Text>Net</Text>
                        <Text>{euro(net)}</Text>
                    </View>
                    <View style={styles.totalRow}>
                        <Text>VAT {invoice.vatPercent} %</Text>
                        <Text>{euro(vat)}</Text>
                    </View>
                    <View style={[styles.totalRow, styles.bold]}>
                        <Text>Total</Text>
                        <Text>{euro(net + vat)}</Text>
                    </View>
                </View>
                <View fixed style={styles.footer}>
                    <Text>{invoice.bank}</Text>
                    <Text
                        render={({ pageNumber, totalPages }) =>
                            `Page ${pageNumber} of ${totalPages}`
                        }
                    />
                </View>
            </Page>
        </Document>
    )
}

const pdf = await renderToBuffer(<InvoiceDocument invoice={sampleInvoice} />)
```

RentnerPDF (React path):

<!-- snippet: web/src/tests/docs/migration/invoice.tsx#invoice -->

```tsx
import {
    createEngine,
    file,
    numberFormat,
    type TableColumn,
} from '@rentnerkev/pdf'
import {
    Cell,
    Document,
    Footer,
    Image,
    Page,
    PageNumber,
    renderToPdf,
    Row,
    Table,
    Text,
    TotalPages,
    View,
} from '@rentnerkev/pdf/react'

const engine = await createEngine({
    fonts: ['fonts/Brand-Regular.ttf', 'fonts/Brand-Bold.ttf'],
})

// Amounts stay integer cents; the engine writes them with the format.
const euro = numberFormat('de-DE', 'EUR')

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

function InvoiceDocument({ invoice }: { invoice: Invoice }) {
    const lines = invoice.items.map((item) => ({
        ...item,
        amountCents: item.quantity * item.unitPriceCents,
    }))
    const net = lines.reduce((sum, line) => sum + line.amountCents, 0)
    const vat = Math.round((net * invoice.vatPercent) / 100)
    return (
        <Document title={`Invoice ${invoice.number}`} lang="en">
            <Page
                size="A4"
                className="px-[57pt] pt-[42pt] pb-[28pt] text-[9pt] leading-[normal]"
            >
                <View className="mb-[28pt] flex justify-between">
                    <Image
                        src={file('logo.png')}
                        alt="Logo"
                        className="w-[120pt]"
                    />
                    <View className="text-right">
                        {invoice.supplier.map((line, index) => (
                            <Text
                                key={line}
                                className={index === 0 ? 'font-bold' : ''}
                            >
                                {line}
                            </Text>
                        ))}
                    </View>
                </View>
                <Text className="mb-[6pt] text-[7pt] text-gray-500">
                    {invoice.supplier.join(' · ')}
                </Text>
                <View className="mb-[24pt] flex justify-between">
                    <View>
                        {invoice.customer.map((line) => (
                            <Text key={line}>{line}</Text>
                        ))}
                    </View>
                    <View>
                        <Text>Invoice date: {invoice.date}</Text>
                        <Text>Customer no.: {invoice.customerNumber}</Text>
                    </View>
                </View>
                <Text role="h1" className="mb-[12pt] text-[16pt] font-bold">
                    Invoice {invoice.number}
                </Text>
                <Table
                    data={lines}
                    columns={columns}
                    cellClassName="px-[3pt] py-[3pt]"
                    headerClassName="border-b border-gray-900 font-bold"
                    rowClassName="even:bg-gray-100"
                />
                <Table
                    columns={[
                        { width: '1fr' },
                        { align: 'right', format: euro },
                    ]}
                    cellClassName="py-[2pt]"
                    className="mt-[10pt] ml-auto w-[200pt]"
                >
                    <Row>
                        <Cell>Net</Cell>
                        <Cell value={net} />
                    </Row>
                    <Row>
                        <Cell>VAT {invoice.vatPercent} %</Cell>
                        <Cell value={vat} />
                    </Row>
                    <Row className="font-bold">
                        <Cell>Total</Cell>
                        <Cell value={net + vat} />
                    </Row>
                </Table>
                <Footer className="flex justify-between text-[7pt] text-gray-500">
                    <Text>{invoice.bank}</Text>
                    <Text>
                        Page <PageNumber /> of <TotalPages />
                    </Text>
                </Footer>
            </Page>
        </Document>
    )
}

const pdf = await renderToPdf(<InvoiceDocument invoice={sampleInvoice} />, {
    engine,
})
```

What changed:

- `StyleSheet` → classes; the style object and the `Cells` helper disappear.
- The item table is a data table: rows stay data, cents stay integers and the column `format` writes them; zebra rows are `rowClassName="even:bg-gray-100"`, the header row repeats on further pages.
- The totals are a two-column element table whose `value` cells use the same format.
- The footer is a `Footer` with `PageNumber`/`TotalPages` instead of an absolutely positioned `fixed` view with a `render` function.
- The engine reads the fonts once and is reused; `file()` reads the logo for each document.

S14 in [`benchmarks/`](../benchmarks/README.md) measures this invoice through RentnerPDF's authoring paths (the React path adds the cost of React's server rendering to the engine's); S1–S5 compare RentnerPDF with React-PDF and pdfmake. The [benchmark report](benchmarks.md) has the numbers.
