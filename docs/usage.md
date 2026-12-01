# Usage guide

How to build PDFs with RentnerPDF from React and TypeScript. Coming from React-PDF? Read [Migrating from React-PDF](migrating-from-react-pdf.md) next to this guide. Framework setups (Node.js, Bun, TanStack Start, Next.js) are in the [recipes](recipes/README.md).

> [!IMPORTANT]
> RentnerPDF is pre-release: there is **no npm package yet**. Install it from packed tarballs (below). APIs may still change before `1.0.0`.

Every TypeScript example in this guide is a region of a file in [`web/src/tests/docs/`](../web/src/tests/docs/), type-checked and rendered by `bun test`.

- [Install](#install)
- [Quick start](#quick-start)
- [Authoring paths](#authoring-paths): own JSX runtime, React, factories
- [Engine](#engine): options, backends, render methods
- [Components](#components)
- [Styling](#styling): `className`, `style`, themes
- [Tables](#tables)
- [Page templates and placeholders](#page-templates-and-placeholders)
- [Images, SVG, links and bookmarks](#images-svg-links-and-bookmarks)
- [PDF/A and attachments](#pdfa-and-attachments)
- [Accessibility: tagged PDF and PDF/UA-1](#accessibility-tagged-pdf-and-pdfua-1)
- [Errors, warnings and diagnostics](#errors-warnings-and-diagnostics)
- [Limits](#limits)
- [Performance](#performance)
- [Playground](#playground)

## Install

Requirements: Node.js 22.14+ or Bun 1.4+; React 19 only for `@rentnerkev/pdf/react`.

| Package                      | Content                                                                                               |
| ---------------------------- | ----------------------------------------------------------------------------------------------------- |
| `@rentnerkev/pdf`            | Engine, components, factories, JSX runtime; zero dependencies                                         |
| `@rentnerkev/pdf-<platform>` | Native engine for Windows (x64, arm64) and Linux (x64, arm64; glibc and musl), an optional dependency |
| `@rentnerkev/pdf-wasm`       | WebAssembly engine for macOS, browsers and edge runtimes, used when no native engine loads            |

Until the first release, build the packages from a clone ([requirements](../README.md#development): Bun 1.4.5 and rustup; wasm-bindgen only for the WebAssembly engine). On Windows and Linux the native engine is enough:

```sh
bun install --frozen-lockfile
bun run build:native     # native engine for this machine
bun run pack:packages    # TypeScript build + tarballs
```

For the WebAssembly engine (macOS, browsers), build it too and pass it to the assembly:

```sh
bun run build:wasm
bun run build:ts && bun .github/scripts/release/assemble-packages.ts --native web/src/native --wasm web/src/wasm/pkg --out packages
```

`packages/tarballs/` then holds `rentnerkev-pdf-0.0.0.tgz`, the native package of this machine (for example `rentnerkev-pdf-win32-x64-msvc-0.0.0.tgz`) and, with the second command, `rentnerkev-pdf-wasm-0.0.0.tgz`. Install the main package together with the engine you need:

```sh
bun add <clone>/packages/tarballs/rentnerkev-pdf-0.0.0.tgz <clone>/packages/tarballs/rentnerkev-pdf-win32-x64-msvc-0.0.0.tgz
npm install <clone>/packages/tarballs/rentnerkev-pdf-0.0.0.tgz <clone>/packages/tarballs/rentnerkev-pdf-win32-x64-msvc-0.0.0.tgz
bun add <clone>/packages/tarballs/rentnerkev-pdf-0.0.0.tgz <clone>/packages/tarballs/rentnerkev-pdf-wasm-0.0.0.tgz   # macOS
```

`bun run build:native` builds the native package for the machine it runs on; on other platforms use the WebAssembly tarball. Bun prints a 404 warning for the native package (for example `GET https://registry.npmjs.org/@rentnerkev%2fpdf-win32-x64-msvc - 404`) because the main package's optional dependency is not on npm yet; the tarball next to it satisfies it.

## Quick start

<!-- snippet: web/src/tests/docs/usage/quick-start.tsx#quick-start -->

```tsx
/** @jsxImportSource @rentnerkev/pdf */
import { writeFile } from 'node:fs/promises'
import { Document, Page, render, Text, View } from '@rentnerkev/pdf'

function Invoice({ number, total }: { number: string; total: string }) {
    return (
        <Document title={`Invoice ${number}`} lang="en">
            <Page size="A4" className="p-page text-sm">
                <View className="mb-8 flex justify-between">
                    <Text role="h1" className="text-2xl font-bold">
                        Invoice {number}
                    </Text>
                    <Text className="text-gray-500">Muster GmbH</Text>
                </View>
                <Text>Total: {total}</Text>
            </Page>
        </Document>
    )
}

const pdf = await render(<Invoice number="2026-001" total="1.234,56 €" />)
await writeFile('invoice.pdf', pdf)
```

Text sizes, spacing and colors are Tailwind CSS v4 utilities; `p-page` is RentnerPDF's 20 mm page padding token. The bundled Noto Sans family is the default font.

## Authoring paths

| Path                                                   | Use it for                                                     | Imports                                                |
| ------------------------------------------------------ | -------------------------------------------------------------- | ------------------------------------------------------ |
| Own JSX runtime (`jsxImportSource: '@rentnerkev/pdf'`) | Node.js/Bun services without React; fastest, zero dependencies | `@rentnerkev/pdf`                                      |
| React (`@rentnerkev/pdf/react`)                        | React projects: hooks, context, `use()`, the app's JSX setup   | `@rentnerkev/pdf/react` + engine from the main package |
| Factories (`document()`, `page()`, `view()`, …)        | Generated documents, tools, tests; what both JSX paths build   | `@rentnerkev/pdf`                                      |

Both JSX paths use the same component names and props and render byte-identical PDFs, so switching is an import change.

### Own JSX runtime

Per file, put `/** @jsxImportSource @rentnerkev/pdf */` first (as in the quick start). For a folder of PDF components, give it a tsconfig:

```json
{
    "extends": "../../tsconfig.json",
    "compilerOptions": {
        "jsx": "react-jsx",
        "jsxImportSource": "@rentnerkev/pdf"
    },
    "include": ["."]
}
```

- Components run inside `render()`, so they may be `async` and load their data.
- `createContext()`/`useContext()` work like React's; in an `async` component, read context before the first `await`.
- The development runtime (`"jsx": "react-jsxdev"`, Bun's default) records where each element was written; errors and warnings then name the file and line.
- `Fragment`, keys (accepted and ignored) and components returning strings or numbers inside `Text` work as in React. Hooks other than `useContext` do not exist here: use React for them.

### React

<!-- snippet: web/src/tests/docs/usage/react.tsx#render -->

```tsx
import { createContext, use, useContext } from 'react'
import { createEngine, type TableColumn } from '@rentnerkev/pdf'
import {
    Document,
    Page,
    PageNumber,
    renderToPdf,
    Table,
    Text,
    TotalPages,
} from '@rentnerkev/pdf/react'

interface Item {
    readonly name: string
    readonly cents: number
}

interface InvoiceData {
    readonly number: string
    readonly items: readonly Item[]
}

const engine = await createEngine()
const Accent = createContext('text-teal-700')

const columns = [
    { key: 'name', header: 'Item', width: '1fr' },
    {
        key: 'cents',
        header: 'Amount',
        width: '30mm',
        align: 'right',
        sum: true,
        format: { minorUnits: 2, decimal: ',', group: '.', suffix: ' €' },
    },
] satisfies TableColumn<Item>[]

function Invoice({ invoice }: { invoice: Promise<InvoiceData> }) {
    const data = use(invoice) // renderToPdf waits for the data
    const accent = useContext(Accent)
    return (
        <Document title={`Invoice ${data.number}`} lang="en">
            <Page
                size="A4"
                className="p-page text-sm"
                footer={
                    <Text className="text-right text-xs">
                        Page <PageNumber /> of <TotalPages />
                    </Text>
                }
            >
                <Text role="h1" className={`mb-6 text-2xl ${accent}`}>
                    Invoice {data.number}
                </Text>
                <Table
                    data={data.items}
                    columns={columns}
                    cellClassName="px-2 py-1"
                    headerClassName="border-b font-bold"
                    footer={{ label: 'Total', className: 'font-bold' }}
                />
            </Page>
        </Document>
    )
}

// In a route handler or server function:
export async function invoiceResponse(id: string): Promise<Response> {
    const pdf = await renderToPdf(<Invoice invoice={loadInvoice(id)} />, {
        engine,
        timeoutMs: 10_000,
    })
    return new Response(pdf, {
        headers: { 'content-type': 'application/pdf' },
    })
}
```

- Keep the project's JSX setup; `react` and `react-dom` 19 are optional peer dependencies.
- Load data with `use()` (inside or outside `<Suspense>`), not with `async` components. Every error React reports fails the render, also inside `<Suspense>`, with React's `componentStack`. `timeoutMs` and `signal` abort a render that takes too long (`ABORTED`), React and the engine alike.
- `renderToPdfDetailed()` returns page count, warnings and wrap diagnostics like `engine.renderDetailed()`. Without `engine`, the default engine of `render()` is used.
- Run servers with `NODE_ENV=production`: React's development build is about five times slower on element-heavy documents.
- Effects never run and state keeps its initial value: a document is rendered once.

### Factories

<!-- snippet: web/src/tests/docs/usage/factories.tsx#factories -->

```tsx
import {
    document,
    page,
    pageNumber,
    render,
    table,
    text,
    totalPages,
    view,
} from '@rentnerkev/pdf'

const report = document({ title: 'Report', lang: 'en' }, [
    page(
        {
            size: 'A4',
            className: 'p-page',
            footer: text({ className: 'text-xs text-right' }, [
                'Page ',
                pageNumber(),
                ' of ',
                totalPages(),
            ]),
        },
        [
            text({ role: 'h1', className: 'text-2xl font-bold' }, 'Report'),
            view({ className: 'mt-4 flex gap-4' }, [
                text({ className: 'flex-1' }, 'Left column'),
                text({ className: 'flex-1' }, 'Right column'),
            ]),
            table({
                data: [{ month: 'January', cents: 125_000 }],
                columns: [
                    { key: 'month', header: 'Month', width: '1fr' },
                    {
                        key: 'cents',
                        header: 'Revenue',
                        format: { minorUnits: 2 },
                    },
                ],
            }),
        ],
    ),
])

const pdf = await render(report)
```

`renderToIr()` turns JSX into the same data, for logging and snapshot tests:

<!-- snippet: web/src/tests/docs/usage/factories.tsx#ir -->

```tsx
/** @jsxImportSource @rentnerkev/pdf */
import { Document, Page, renderToIr, Text } from '@rentnerkev/pdf'

const ir = await renderToIr(
    <Document title="Snapshot">
        <Page>
            <Text>Hello</Text>
        </Page>
    </Document>,
)
// ir.pages[0].children[0] is { t: 'text', text: 'Hello' }
```

## Engine

<!-- snippet: web/src/tests/docs/usage/engine.tsx#create -->

```tsx
import { readFile } from 'node:fs/promises'
import { createEngine } from '@rentnerkev/pdf'

// Create the engine once (at startup) and reuse it for every render: it
// keeps fonts, parsed classes and decoded images between renders.
export const engine = await createEngine({
    fonts: [
        await readFile('fonts/Brand-Regular.ttf'),
        await readFile('fonts/Brand-Bold.ttf'),
    ],
    theme: { '--color-brand': '#0f766e' },
    strict: process.env.NODE_ENV === 'development',
})
```

| Option                | Default  | Meaning                                                                                                                                                                                                           |
| --------------------- | -------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `fonts`               | `[]`     | TrueType/OpenType files as bytes (`Uint8Array` or `ArrayBuffer`). The first font's family is the default; every font is a fallback for missing characters; [`registerFont()`](#fonts-later-and-closing) adds more |
| `defaultFont`         | `true`   | Registers the bundled Noto Sans (Regular, Bold, Italic, Bold Italic; Latin, Greek, Cyrillic)                                                                                                                      |
| `theme`               | –        | App design tokens: `themeFromCss()`/`themeFromCssFile()` results, `{ '--token': value }` overrides, or a list ([themes](#themes))                                                                                 |
| `rootFontSize`        | `16`     | CSS pixels per `rem`: `p-4` = 1 rem = 12 pt                                                                                                                                                                       |
| `strict`              | `false`  | Class and value warnings become `UNSUPPORTED_CLASS` errors ([strict mode](#strict-mode))                                                                                                                          |
| `cache.imageBytesMax` | 64 MiB   | Cache of decoded images, SVGs and letterhead PDFs, found by content; `0` disables it                                                                                                                              |
| `cache.shapedRunsMax` | 16,384   | Cache of shaped text runs (labels, cells, short lines) from their second occurrence; `0` disables it                                                                                                              |
| `threads`             | `'auto'` | Native: documents rendering at once and the pool that shapes a document's paragraphs; one per core. WebAssembly has one                                                                                           |
| `limits`              | –        | Overrides of the [limits](#limits) for untrusted input, or `'unlimited'` for trusted batch jobs                                                                                                                   |
| `backend`             | `'auto'` | `'native'`, `'wasm'`, or `'auto'`: native where the addon loads, else WebAssembly with a one-time console hint                                                                                                    |
| `wasmModule`          | –        | The `.wasm` module (bytes, URL or `WebAssembly.Module`) for runtimes that cannot read it next to the package, such as Workers                                                                                     |

Caches and threads never change the output: every thread count and cache state renders the same bytes.

<!-- snippet: web/src/tests/docs/usage/engine.tsx#options -->

```tsx
// A service that renders documents from untrusted input: four threads,
// tighter limits and a larger cache of shaped text.
export const service = await createEngine({
    threads: 4,
    cache: { shapedRunsMax: 50_000 },
    limits: { maxPages: 500, maxImagePixels: 25_000_000 },
})

// Trusted batch jobs can lift every limit.
export const batchJobs = await createEngine({ limits: 'unlimited' })
```

Render methods take a JSX element or a factory document:

<!-- snippet: web/src/tests/docs/usage/engine.tsx#render -->

```tsx
import { Document, Page, Text } from '@rentnerkev/pdf'

const letter = (
    <Document title="Letter">
        <Page size="A4" className="p-page">
            <Text className="text-brand">Dear Ms Musterfrau,</Text>
        </Page>
    </Document>
)

// Off the event loop on the native backend.
const pdf: Uint8Array = await engine.render(letter)

// Page count, warnings and wrap diagnostics as well.
const { pageCount, warnings, diagnostics } = await engine.renderDetailed(letter)

// On the calling thread; components must be synchronous.
const sameBytes: Uint8Array = engine.renderSync(letter)
```

`render(element)` from the main package creates a default engine (bundled fonts, default options) on first use and reuses it; use your own engine for fonts, themes or `strict`.

**Backends.** Both render the same input to the same bytes. The native engine renders on its own threads, off the event loop: at most `threads` documents at once, further renders wait in order (`engine.stats().rendersQueued`). The WebAssembly engine renders on the calling thread: `render()` returns a promise but blocks the thread while it works.

<!-- snippet: web/src/tests/docs/usage/engine.tsx#backend -->

```tsx
const wasm = await createEngine({ backend: 'wasm' })
const backend = wasm.backend // 'wasm'; 'auto' gives 'native' where the addon loads
```

### Cancellation

Every render takes a `signal`. An aborted signal rejects the render with `ABORTED` (the signal's reason as `cause`) at once; the native engine stops working on the document at its next page or paragraph, and a render still waiting for a thread never starts. A WebAssembly render blocks its thread, so only a signal that aborted before it started stops it.

<!-- snippet: web/src/tests/docs/usage/engine.tsx#cancel -->

```tsx
import { RentnerPdfError } from '@rentnerkev/pdf'

// The client went away: the render rejects with ABORTED at once, and the
// native engine stops at its next page or paragraph.
const controller = new AbortController()
const rendering = engine.render(letter, { signal: controller.signal })
controller.abort()
let cancelled = ''
try {
    await rendering
} catch (error) {
    if (error instanceof RentnerPdfError) cancelled = error.code // 'ABORTED'
}

// A time limit for one render.
const inTime = await engine.render(letter, {
    signal: AbortSignal.timeout(10_000),
})
```

### Many documents

`renderMany()` takes an array, a generator or an async iterable (a database cursor) of documents and yields each document's result in input order: `{ ok: true, index, pdf, pageCount, warnings, diagnostics }` or `{ ok: false, index, error }`. It reads the next document only when one of `concurrency` slots is free (default: twice the engine's threads; one on WebAssembly), so neither the input nor the results pile up, and limits apply to each document on its own. `stopOnError: true` ends the batch at the first failure instead; `signal` and breaking out of the loop cancel the documents in progress.

<!-- snippet: web/src/tests/docs/usage/engine.tsx#many -->

```tsx
const names = ['Ms Musterfrau', 'Mr Mustermann', 'Dr Beispiel']

// Results arrive in input order as they are ready. The next document is
// read only when a slot is free, so a generator of 100,000 letters needs
// the memory of a few; a failed document does not end the batch.
let batchPages = 0
for await (const result of engine.renderMany(
    names.map((name) => (
        <Document title="Letter">
            <Page size="A4" className="p-page">
                <Text>Dear {name},</Text>
            </Page>
        </Document>
    )),
)) {
    if (result.ok)
        batchPages += result.pageCount // and store result.pdf
    else console.error(`letter ${result.index} failed`, result.error)
}
```

### Streams

`renderToStream()` returns the PDF as a `ReadableStream` of 64 KiB chunks; cancelling the stream cancels the render. The engine writes the whole document before the first chunk, because the PDF writer (krilla) keeps the document until it is finished; writing pages into the stream while they are rendered is planned after 1.0.

<!-- snippet: web/src/tests/docs/usage/engine.tsx#stream -->

```tsx
// The PDF as a stream of chunks, for example as a response body.
export const download = (): Response =>
    new Response(engine.renderToStream(letter), {
        headers: { 'content-type': 'application/pdf' },
    })
```

### Fonts later, and closing

`engine.registerFont(bytes)` adds a font while the engine runs. A render uses the fonts the engine has when its document reaches the engine (after its components are evaluated): renders already there keep their fonts, later ones use the new font. It works like a font appended to `fonts`, except that the default family never changes: a new family comes last in the fallback chain, a font of a family you registered before adds a face (a bold face, say), and a font of the bundled Noto Sans family replaces it. Invalid fonts reject with `UNSUPPORTED_FONT`, oversized ones with `LIMIT_EXCEEDED`.

`engine.close()` releases the engine: its memory, caches and threads, or the WebAssembly instance. From the call on, every method rejects with `ENGINE_CLOSED`; renders still in progress are cancelled and reject with `ABORTED` (native ones stop at their next page or paragraph), and the promise resolves once they have stopped. Engines support `using` and `await using`; the worker engine of `@rentnerkev/pdf/worker` has the same `registerFont()` and `close()`.

<!-- snippet: web/src/tests/docs/usage/engine.tsx#lifecycle -->

```tsx
// Fonts can come later, for example a font uploaded by a tenant: renders
// that reach the engine afterwards use it, renders already running keep
// their fonts, and documents that do not use it keep their bytes.
await engine.registerFont(await readFile('fonts/NotoSansHebrew-Regular.ttf'))
const greeting = await engine.renderDetailed(
    <Document title="Greeting" lang="he">
        <Page size="A4" className="p-page">
            <Text>שלום</Text>
        </Page>
    </Document>,
)

// close() releases the engine (memory, caches, threads, the WebAssembly
// instance): renders still running reject with ABORTED, later calls with
// ENGINE_CLOSED. `await using` closes it at the end of the scope.
let closedCode = ''
{
    await using scoped = await createEngine()
    await scoped.render(letter)
    await scoped.close()
    try {
        await scoped.render(letter)
    } catch (error) {
        if (error instanceof RentnerPdfError) closedCode = error.code // 'ENGINE_CLOSED'
    }
}
```

## Components

The same components exist in `@rentnerkev/pdf` (own runtime) and `@rentnerkev/pdf/react`. `Page`, `View`, `Text`, `Image`, `Svg`, `Table`, `Row`, `Cell`, `Link` and `Keep` take `className` and `style`.

| Component                            | Props (besides `className`, `style`)                                                                                                                                            | Children                                               |
| ------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------ |
| `Document`                           | `title`, `author`, `subject`, `keywords`, `lang`, `creator`, `creationDate`                                                                                                     | `Page`s                                                |
| `Page`                               | `size` (`'A3'`, `'A4'`, `'A5'`, `'Letter'`, `'Legal'`, `{ width, height }` in pt), `orientation`, `header`, `footer`, `first`, `odd`, `even`, `last`, `numbering`, `letterhead` | content                                                |
| `View`                               | `id`, `bookmark`, `marker`, `role`, `lang`                                                                                                                                      | content                                                |
| `Text`                               | `id`, `bookmark`, `marker`, `role` (`'h1'` … `'h6'` become bookmarks), `lang`, `alt`                                                                                            | strings, numbers, `PageNumber`, `TotalPages`, `Marker` |
| `Image`                              | `src` (bytes), `alt`, `role`, `id`, `bookmark`                                                                                                                                  | –                                                      |
| `Svg`                                | `src` (markup or bytes), `alt`, `role`, `id`, `bookmark`                                                                                                                        | –                                                      |
| `Table`, `Row`, `Cell`               | see [Tables](#tables)                                                                                                                                                           | `Row`s, `Cell`s, content                               |
| `Link`                               | `href` (`#id`, `https:`, `http:`, `mailto:`, `tel:`) and the `View` props                                                                                                       | content                                                |
| `Anchor`                             | `id`, `bookmark`                                                                                                                                                                | –                                                      |
| `PageBreak`                          | –                                                                                                                                                                               | –                                                      |
| `Keep`                               | `withNext` and the `View` props                                                                                                                                                 | content                                                |
| `PageNumber`, `TotalPages`, `Marker` | `format`; `scope` (`'document'`, `'section'`); `name`, `select`                                                                                                                 | –                                                      |

"Content" is `View`, `Text`, `Image`, `Svg`, `Table`, `Link`, `Anchor`, `PageBreak` and `Keep`. Text belongs inside `Text` (or a `Cell`); white space between boxes is ignored. Nested elements inside `Text` (inline bold, inline links) are not supported yet.

### Document and Page

<!-- snippet: web/src/tests/docs/usage/components.tsx#document -->

```tsx
const pdf = await render(
    <Document
        title="Invoice 2026-001"
        author="Muster GmbH"
        subject="Invoice"
        keywords={['invoice', '2026']}
        lang="de-DE"
        creator="Billing 4.2"
        creationDate="2026-12-01"
    >
        {pages}
        <Page size="A4" className="p-page">
            {layout}
            {flow}
        </Page>
    </Document>,
)
```

Without `creationDate` the PDF has no date, so the same input always gives the same bytes. The producer is always `RentnerPDF <version>`.

<!-- snippet: web/src/tests/docs/usage/components.tsx#page -->

```tsx
const pages = (
    <>
        <Page size="A4" className="p-page">
            <Text>A4 portrait with 20 mm padding (the p-page token)</Text>
        </Page>
        <Page size="A5" orientation="landscape" className="px-[15mm] py-[10mm]">
            <Text>A5 landscape</Text>
        </Page>
        <Page size={{ width: 283.46, height: 425.2 }} className="p-4">
            <Text>100 × 150 mm label (sizes in points)</Text>
        </Page>
    </>
)
```

A `Page` is a template: its content flows onto as many pages as it needs. Page padding is the margin; `header` and `footer` sit inside it ([templates](#page-templates-and-placeholders)).

### View and Text

`View` is a block box; `flex` and `grid` classes make it a flex or grid container (CSS defaults: `flex` lays out in a row).

<!-- snippet: web/src/tests/docs/usage/components.tsx#view-text -->

```tsx
const layout = (
    <View className="grid grid-cols-[1fr_40mm] gap-4">
        <View className="flex flex-col gap-1">
            <Text role="h2" className="text-lg font-semibold">
                Muster GmbH
            </Text>
            <Text>Musterstraße 1, 12345 Musterstadt</Text>
        </View>
        <Text className="text-right">
            {3} items, due in {14} days
        </Text>
    </View>
)
```

### Page flow

<!-- snippet: web/src/tests/docs/usage/components.tsx#flow -->

```tsx
const flow = (
    <>
        <Keep withNext>
            <Text role="h2" className="text-lg font-bold">
                Terms
            </Text>
        </Keep>
        <Text className="widows-3 orphans-3">Long paragraph …</Text>
        <Keep className="mt-4">
            <Text>This block moves to the next page as a whole …</Text>
            <Text>… if it does not fit on this one.</Text>
        </Keep>
        <PageBreak />
        <Text>Appendix A starts on a new page.</Text>
        <Text className="break-before-page">So does appendix B.</Text>
    </>
)
```

| Want                                 | Use                                                         |
| ------------------------------------ | ----------------------------------------------------------- |
| Start the next content on a new page | `<PageBreak />`, `break-before-page`, `break-after-page`    |
| Keep a block on one page             | `<Keep>`, `break-inside-avoid`                              |
| Keep a heading with what follows     | `<Keep withNext>`, `keep-with-next` (= `break-after-avoid`) |
| Control lines at page breaks         | `widows-*`, `orphans-*` (default 2)                         |

A kept block that is taller than a page is split anyway; `renderDetailed()` reports it ([diagnostics](#wrap-diagnostics)).

## Styling

### className

`className` follows Tailwind CSS v4: the same names, units like the browser (`px` = 0.75 pt, `rem` = 12 pt), print units everywhere (`w-[42mm]`, `text-[10pt]`), arbitrary values, `/opacity` modifiers, important (`p-4!`) and "last class wins" per property, like `tailwind-merge`. No Tailwind build step runs; the engine parses the classes. `clsx`, `cn()` and `twMerge()` return strings, so they work unchanged:

<!-- snippet: web/src/tests/docs/usage/styling.tsx#classname -->

```tsx
import { clsx } from 'clsx'
import { Document, Page, Text, View } from '@rentnerkev/pdf'

function Badge({ overdue }: { overdue: boolean }) {
    return (
        <Text
            className={clsx(
                'rounded px-2 py-0.5 text-xs font-semibold',
                overdue
                    ? 'bg-red-100 text-red-700'
                    : 'bg-teal-50 text-teal-700',
            )}
        >
            {overdue ? 'Overdue' : 'Open'}
        </Text>
    )
}
```

The [support matrix](tailwind-support.md) lists every utility with what it does on paper: rendered, parsed with rendering planned (for example `rounded`, `opacity-*`, `underline`), unsupported with advice, or without effect.

Variants with a meaning on paper are active: `first:`, `last:`, `only:`, `odd:`, `even:`, `ltr:`, `rtl:` and `print:` (always). Interactive, dark-mode and responsive variants (`hover:`, `dark:`, `md:`, …) never match and produce an `IGNORED_VARIANT` warning, so components shared with the web app still render.

<!-- snippet: web/src/tests/docs/usage/styling.tsx#variants -->

```tsx
const rows = ['Consulting', 'Travel', 'Hosting'].map((name) => (
    <Text key={name} className="px-2 py-1 odd:bg-gray-50 last:border-b">
        {name}
    </Text>
))
```

### style

Typed camelCase properties win over `className`, like inline styles. Numbers are points; strings are CSS values (`'5mm'`, `'1rem'`, `'calc(100% - 20mm)'`, `var(--token)`, `oklch(…)`).

<!-- snippet: web/src/tests/docs/usage/styling.tsx#style -->

```tsx
const box = (
    <View
        className="border border-gray-300 p-4"
        style={{
            paddingTop: 24,
            width: '80mm',
            backgroundColor: 'oklch(97% 0.01 180)',
        }}
    >
        <Text style={{ fontSize: 9, lineHeight: 1.4 }}>
            Numbers are points.
        </Text>
    </View>
)
```

### Line breaking

Lines break greedily at spaces and other opportunities. Three class families (inherited, like their CSS properties) change that:

- `hyphens-auto` hyphenates words with the patterns of the text's `lang` (from the text, a view, a table or cell, or the `Document`). Patterns are embedded for German, English, Spanish, French and Italian; `en-GB` uses the English (US) patterns. Without patterns for the language the class has no effect and warns `NO_EFFECT`. Soft hyphens (U+00AD, `\u00AD` in a JSX string) always break with a hyphen (`hyphens-manual`, the default) unless `hyphens-none` is set. Copied or searched text gives the word without the hyphen.
- `text-justify` stretches the spaces of every line but the last; letters are never spaced apart.
- `text-pretty` chooses the breaks of the whole paragraph together (Knuth–Plass): even lines, few hyphens, no lonely last word. `text-balance` gives every line of a heading about the same length.

Typed `style` has `hyphens`, `textAlign: 'justify'` and `textWrapStyle: 'pretty' | 'balance'`.

<!-- snippet: web/src/tests/docs/usage/styling.tsx#line-breaking -->

```tsx
const terms = (
    <View lang="de-DE" className="flex flex-col gap-2 text-sm">
        <Text className="hyphens-auto text-justify">
            Die Zahlungserinnerung betrifft Rechnungsbeträge aus Lieferungen und
            Leistungen des Abrechnungszeitraums.
        </Text>
        <Text lang="en-GB" className="hyphens-auto text-pretty">
            English text in the same document uses the English patterns.
        </Text>
        <Text className="text-xl font-bold text-balance">
            Bericht über die Prüfung des Jahresabschlusses
        </Text>
        <Text>{'Soft hyphens break here: Liefer\u00ADbedingungen'}</Text>
    </View>
)
```

### Themes

The engine starts from Tailwind's default theme plus RentnerPDF's paper tokens (`bg-paper`, `text-ink`, `p-page`). Add the app's tokens from CSS, JS overrides, or both:

<!-- snippet: web/src/tests/docs/usage/styling.tsx#theme -->

```tsx
import { createEngine, themeFromCss } from '@rentnerkev/pdf'

const engine = await createEngine({
    theme: [
        themeFromCss(`
            @theme { --color-brand: #0f766e; --font-display: 'Noto Sans'; }
            .rentner-pdf { --color-brand: #115e59; }
        `),
        { '--spacing-page': '25mm' }, // JS overrides, applied last
    ],
    rootFontSize: 16,
})
const themeWarnings = engine.themeWarnings // INVALID_THEME warnings; [] when sound
```

In Node.js and Bun, read the app's Tailwind entry CSS directly:

<!-- snippet: web/src/tests/docs/usage/styling.tsx#theme-file -->

```tsx
import { themeFromCssFile } from '@rentnerkev/pdf/node'

const appEngine = await createEngine({
    // Follows relative and @rentnerkev/* imports; tailwindcss is built in.
    theme: await themeFromCssFile('src/styles.css'),
})
```

- The reader takes `@theme` blocks, custom properties on `:root` and on `.rentner-pdf` (`scopes` option), and `@media print`; it never runs Tailwind. Keep dark web values on `:root` and paper values in `.rentner-pdf`.
- Override order: Tailwind default → `@rentnerkev/pdf/tailwind.css` → app CSS (`@theme`, `:root`, scopes) → JS overrides.
- Broken CSS never throws: problems are `INVALID_THEME` warnings in `engine.themeWarnings`.

**Editor support.** For completions and hovers, add `@import '@rentnerkev/pdf/tailwind.css';` after `@import 'tailwindcss';` in the app's CSS entry and set `tailwindCSS.classFunctions` (`cn`, `clsx`, `twMerge`), `tailwindCSS.classAttributes` (`rowClassName`, `headerClassName`, `cellClassName`) and, for `className` keys in table `columns` and factory props, `tailwindCSS.experimental.classRegex`: see [Tailwind setup](../README.md#tailwind-setup-pre-release). `@rentnerkev/pdf/tailwind-merge` teaches `twMerge` the print utilities.

## Tables

### Element tables

`Table` holds `Row`s, a `Row` holds `Cell`s. Header rows come first and repeat on every page; footer rows come last and repeat too (`repeatHeader`, `repeatFooter`).

<!-- snippet: web/src/tests/docs/usage/tables.tsx#element-table -->

```tsx
import { Cell, Row, Table } from '@rentnerkev/pdf'

const euro = { minorUnits: 2, decimal: ',', group: '.', suffix: ' €' }

const items = (
    <Table
        columns={[
            { width: '1fr' },
            { width: '20mm', align: 'right' },
            { width: '30mm', align: 'right', sum: true, format: euro },
        ]}
        cellClassName="px-2 py-1"
        className="text-sm"
    >
        <Row header className="border-b font-bold">
            <Cell>Item</Cell>
            <Cell>Qty</Cell>
            <Cell>Amount</Cell>
        </Row>
        <Row className="odd:bg-gray-50">
            <Cell>Consulting</Cell>
            <Cell>8</Cell>
            <Cell value={120_000} />
        </Row>
        <Row className="odd:bg-gray-50">
            <Cell colSpan={2}>Travel expenses (flat rate)</Cell>
            <Cell value={14_550} />
        </Row>
        <Row footer className="border-t font-bold">
            <Cell colSpan={2}>Total</Cell>
            <Cell value={134_550} />
        </Row>
    </Table>
)
```

- `columns[i]`: `width` (points, `'auto'` (default), `'1fr'`, `'30mm'`, `'25%'`, `'min-content'`, `'max-content'`), `align`, and for number columns `sum` and `format`.
- `<Cell value={cents} />` shows an integer in minor units with the column's `format` (`{ minorUnits, decimal, group, prefix, suffix }`); keep money in cents, never floats.
- `cellClassName` applies to every cell first. `colSpan` and `rowSpan` span cells; `align-top`/`align-middle`/`align-bottom` place cell content. Rows never split; a table breaks between rows.
- `odd:`/`even:` count rows within their section, so `odd:bg-gray-50` stripes the body from its first row.
- `runningTotals={{ carryForwardLabel, broughtForwardLabel }}` adds carried-forward and brought-forward rows with the sums of the `sum` columns where the table breaks.

### Data tables

For long tables, pass rows as data: they travel to the engine as compact columns instead of thousands of elements (a 10,000-row table renders in about 0.6 s natively).

<!-- snippet: web/src/tests/docs/usage/tables.tsx#data-table -->

```tsx
import type { TableColumn } from '@rentnerkev/pdf'

interface Booking {
    readonly date: string
    readonly text: string
    readonly cents: number
}

const bookings: Booking[] = Array.from({ length: 2_000 }, (_, index) => ({
    date: `2026-${String((index % 12) + 1).padStart(2, '0')}-01`,
    text: `Booking ${index + 1}`,
    cents: ((index * 7_919) % 50_000) - 10_000,
}))

const columns = [
    { key: 'date', header: 'Date', width: '25mm' },
    { key: 'text', header: 'Text', width: '1fr' },
    {
        key: 'cents',
        header: 'Amount',
        width: '30mm',
        align: 'right',
        sum: true,
        format: euro,
    },
] satisfies TableColumn<Booking>[]

const ledger = (
    <Table
        data={bookings}
        columns={columns}
        cellClassName="px-2 py-0.5"
        headerClassName="bg-gray-100 font-bold"
        rowClassName="odd:bg-gray-50"
        footer={{ label: 'Total', className: 'border-t font-bold' }}
        runningTotals={{
            carryForwardLabel: 'Carried forward',
            broughtForwardLabel: 'Brought forward',
            className: 'italic',
        }}
        className="text-xs"
    />
)
```

- `satisfies TableColumn<Row>[]` checks `key` against the row type; `format` and `sum` are only allowed on number properties. Columns with `format` or `sum` hold integer minor units; others show strings and `String(number)`.
- `rowClassName` (body rows), `headerClassName` (header row from the columns' `header`s), a column's `className` (its body cells), `footer: { label, className }` (grand totals, once at the end).
- Custom cell components and element rows inside a data table are not supported yet.

## Page templates and placeholders

<!-- snippet: web/src/tests/docs/usage/templates.tsx#templates -->

```tsx
import { Marker, Page, PageNumber, Text, TotalPages } from '@rentnerkev/pdf'

const stationery = await readFile('letterhead.pdf')

const report = (
    <Page
        size="A4"
        className="px-[20mm] pt-[45mm] pb-[15mm]"
        letterhead={{ src: stationery }}
        header={
            <Text className="border-b pb-1 text-xs text-gray-500">
                <Marker name="chapter" />
            </Text>
        }
        footer={
            <Text className="text-right text-xs">
                Page <PageNumber /> of <TotalPages />
            </Text>
        }
        first={{ header: null }}
        even={{
            footer: (
                <Text className="text-xs">
                    Page <PageNumber />
                </Text>
            ),
        }}
        last={{ letterhead: null }}
    >
        {chapters}
    </Page>
)
```

- `header` and `footer` repeat on every page the template creates, inside the page padding; the content takes the space between them.
- `first`, `odd`, `even` and `last` override `header`, `footer` or `letterhead` on those pages; `null` removes them. A page takes each from `last`, `first`, `odd`/`even`, then the template.
- `<PageNumber />`, `<TotalPages />` and `<Marker name />` go inside `Text` (or a `Cell`) and become real text after pagination. `marker="chapter"` on a `Text` sets the running marker (like CSS `string-set`); `<Marker select="first" | "last" | "start" | "firstExcept" />` shows it.
- `letterhead={{ src: pdfBytes, page: 0 }}` draws a page of an existing PDF behind the content: company stationery without re-creating it.

Every `Page` is a section. `numbering` restarts or restyles the page numbers (also as PDF page labels); `<TotalPages scope="section" />` counts the section's pages:

<!-- snippet: web/src/tests/docs/usage/templates.tsx#numbering -->

```tsx
const preface = (
    <Page
        size="A4"
        className="p-page"
        numbering={{ start: 1, format: 'lowerRoman' }}
        footer={
            <Text className="text-center text-xs">
                <PageNumber />
            </Text>
        }
    >
        <Text>Preface</Text>
    </Page>
)
const body = (
    <Page
        size="A4"
        className="p-page"
        numbering={{ start: 1 }}
        footer={
            <Text className="text-center text-xs">
                <PageNumber /> / <TotalPages scope="section" />
            </Text>
        }
    >
        {chapters}
    </Page>
)
```

Formats: `'decimal'`, `'lowerRoman'`, `'upperRoman'`, `'lowerAlpha'`, `'upperAlpha'`.

## Images, SVG, links and bookmarks

<!-- snippet: web/src/tests/docs/usage/assets.tsx#images -->

```tsx
import { readFile } from 'node:fs/promises'
import { Image, Svg, View } from '@rentnerkev/pdf'

const logo = await readFile('logo.png') // PNG, JPEG, GIF or WebP bytes
const seal = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 40">
    <circle cx="20" cy="20" r="18" fill="#0f766e" />
</svg>`

const header = (
    <View className="flex items-center justify-between">
        <Image src={logo} alt="Muster GmbH" className="w-32" />
        <Svg src={seal} alt="Seal" className="size-10" />
        <Image src={logo} alt="" className="h-20 w-40 object-contain" />
    </View>
)
```

- `Image` takes the file's bytes (`Uint8Array`, `Buffer` or `ArrayBuffer`): PNG (with alpha), JPEG (embedded unchanged), GIF (first frame) and WebP. RentnerPDF never reads paths or URLs: read or fetch them yourself.
- Sizing works like an HTML `<img>` with Tailwind's preflight: natural size (one image pixel per CSS pixel), at most the container width, aspect ratio kept. With both sizes set, `object-contain`, `object-cover` and `object-*` positions fit it.
- `Svg` takes markup or `.svg` bytes and draws vectors; text uses the engine's fonts. Nothing outside the markup is loaded (raster images inside must be `data:` URLs).
- The same buffer used twice is embedded once, and the engine cache decodes the same logo once across renders.

<!-- snippet: web/src/tests/docs/usage/assets.tsx#links -->

```tsx
import { Anchor, Link, Text } from '@rentnerkev/pdf'

const navigation = (
    <>
        <Text role="h1">Contract</Text>
        <Link href="#terms">
            <Text className="text-blue-700 underline">See the terms</Text>
        </Link>
        <Link href="https://example.com">
            <Text>example.com</Text>
        </Link>
        <Link href="mailto:info@example.com">
            <Text>info@example.com</Text>
        </Link>
        <Text role="h2" id="terms" className="break-before-page">
            Terms
        </Text>
        <Anchor id="appendix" bookmark="Appendix" />
        <Text role="h2" bookmark={false}>
            Not in the outline
        </Text>
    </>
)
```

- `Link` wraps boxes (inline links in a paragraph need inline text runs, which are not supported yet). `#id` jumps to a node with that `id` or an `Anchor`; ids also work from other documents (`contract.pdf#terms`).
- `Text` with `role="h1"` … `"h6"` becomes a bookmark at its level. `bookmark="Title"` or `{ title, level }` adds or renames one; `false` removes it.

## PDF/A and attachments

`standard` makes the PDF conform to PDF/A-2b, 2u, 3b or 3u (`'pdf-a-2b'` … `'pdf-a-3u'`; `'pdf-ua-1'` is [accessibility](#accessibility-tagged-pdf-and-pdfua-1)): the engine writes the sRGB output intent and the conformance level into the metadata and validates the document while writing it. What the standard forbids fails with `STANDARD_VIOLATION` and the path instead of producing an invalid file: a missing `creationDate`, letterheads (pages of other PDFs), characters no font covers, attachments in PDF/A-2, attachments without `mimeType` or `description` in PDF/A-3. `attachments` embed files, in PDF/A-3 or without a standard:

<!-- snippet: web/src/tests/docs/usage/standards.tsx#standards -->

```tsx
const archived = (
    <Document
        title="Annual report 2026"
        lang="en-GB"
        creationDate="2026-12-01T09:30:00+01:00" // PDF/A needs a date
        standard="pdf-a-3b"
        attachments={[
            {
                name: 'revenue.csv',
                src: csv, // bytes, or a string embedded as UTF-8
                mimeType: 'text/csv',
                description: 'Monthly revenue behind the charts',
                relationship: 'Data',
            },
        ]}
    >
        <Page className="p-page">
            <Text role="h1">Annual report 2026</Text>
        </Page>
    </Document>
)
```

`relationship` (`Source`, `Data`, `Alternative`, `Supplement`, `Unspecified`) is written in PDF/A-3; `modificationDate` is optional (PDF/A-3 falls back to `creationDate`, the engine never reads the clock). For electronic invoices, `facturX={{ conformanceLevel: 'EN 16931' }}` adds the Factur-X / ZUGFeRD descriptor; see the [ZUGFeRD recipe](recipes/zugferd.md). The same props work with React and the `document()` factory.

## Accessibility: tagged PDF and PDF/UA-1

`tagged` on `Document` writes a structure tree, so screen readers, reflow and text export follow headings, lists and tables in reading order. `standard="pdf-ua-1"` also makes the file a PDF/UA-1 document (ISO 14289-1): tagged, with the title in the viewer's title bar and the PDF/UA identification in its metadata.

<!-- snippet: web/src/tests/docs/usage/accessibility.tsx#tagged -->

```tsx
import {
    Cell,
    Document,
    Image,
    Page,
    PageNumber,
    Row,
    Svg,
    Table,
    Text,
    View,
} from '@rentnerkev/pdf'

const report = (
    <Document title="Annual report" lang="en" standard="pdf-ua-1">
        <Page
            className="p-page"
            footer={
                <Text className="text-xs">
                    Page <PageNumber />
                </Text>
            }
        >
            <Text role="h1">Annual report</Text>
            <Text>Revenue grew in every region.</Text>
            <Svg src={chart} alt="Bar chart: revenue rose each quarter" />
            <Image src={logo} alt="" className="w-16" />
            <View role="list">
                <View role="listitem" className="flex gap-2">
                    <Text role="label">1.</Text>
                    <Text>The north opened two sites.</Text>
                </View>
            </View>
            <Table>
                <Row header>
                    <Cell>Region</Cell>
                    <Cell>Revenue</Cell>
                </Row>
                <Row>
                    <Cell role="th">North</Cell>
                    <Cell>1,200 €</Cell>
                </Row>
            </Table>
            <Text lang="de">Vielen Dank.</Text>
        </Page>
    </Document>
)
```

- **Reading order** is the order of your elements, not where they end up on the page (`order-*`, absolute positioning). A paragraph or table that continues on the next page stays one element.
- **Roles:** a `Text` is a paragraph unless its `role` says `h1`–`h6`, `caption`, `blockquote`, `code` or `label`; a `View` has no element of its own unless its `role` is `section`, `article`, `part`, `div`, `blockquote`, `figure` (with `alt`), `list`, `listitem` or a text role. Unknown roles are `UNKNOWN_ROLE` warnings.
- **Images and SVGs** are figures and need `alt`. `alt=""` or `role="artifact"` marks decoration. A missing `alt` is a `MISSING_ALT_TEXT` warning, an `INVALID_DOCUMENT` error in strict mode and a `STANDARD_VIOLATION` in PDF/UA-1. A `View role="figure" alt="…"` describes a chart built from several elements.
- **Tables:** header rows hold column headers; `<Cell role="th">` in a body row is a row header. `scope="col" | "row" | "both"` overrides that. `role="presentation"` on a `Table` that only arranges content leaves the table structure out.
- **Artifacts:** headers, footers and their page numbers, page backgrounds, borders and backgrounds of boxes, header rows repeated on later pages and running totals are left out of the structure, as is anything with `role="artifact"`.
- **Links** are described by their text (or the `alt` of their images); **`lang`** on any node marks text in another language.
- **PDF/UA-1 needs** `title`, `lang`, alt text for every image that is not decorative and fonts that have every character; letterheads (embedded PDF pages) are not allowed. CI validates the output with veraPDF.

## Languages, scripts and fonts

The bundled Noto Sans covers Latin, Greek and Cyrillic. For other scripts and emoji, register fonts that cover them; text falls back per character through the registered fonts.

<!-- snippet: web/src/tests/docs/usage/i18n.tsx#fonts -->

```tsx
import { readFile } from 'node:fs/promises'
import { createEngine, Document, Page, Text, View } from '@rentnerkev/pdf'

// Text falls back per character: the font-family stack, the default family
// (the first registered font's), every registered font in this order, then
// the bundled Noto Sans. Emoji prefer color fonts.
const engine = await createEngine({
    fonts: [
        await readFile('fonts/NotoSansHebrew-Regular.ttf'),
        await readFile('fonts/NotoColorEmoji.ttf'), // COLR or CBDT
        await readFile('fonts/OpenSans-Variable.ttf'), // one file, every weight
    ],
})
```

- **Fallback order:** the `font-family` stack (`font-['Inter',sans-serif]`), the default family (the first registered font's), every other registered font in registration order, then the bundled Noto Sans. Emoji (`😀`, `👍🏽`, `🇩🇪`, `1️⃣`, joined sequences) prefer color fonts (COLR, CBDT, sbix) and stay one glyph; other characters prefer fonts without color glyphs. Characters no font covers draw as empty boxes and produce a `MISSING_GLYPH` warning; `strict` makes it a `FONT_NOT_FOUND` error.
- **Scripts:** Arabic, Hebrew, Devanagari, Thai, Chinese and other scripts are shaped with their script and the text's `lang` (for language-specific forms). Thai, Lao, Khmer and Myanmar break between dictionary words; Chinese and Japanese between characters, never before closing punctuation.

`dir="rtl"` (on `Document`, `View`, `Text`, `Table` or `Cell`) works like HTML's `dir`:

<!-- snippet: web/src/tests/docs/usage/i18n.tsx#direction -->

```tsx
const invoice = (
    <Document lang="he" dir="rtl">
        <Page className="p-page">
            {/* text-start is the right edge, flex rows run right to left */}
            <Text className="text-start text-lg font-bold">חשבונית 2026</Text>
            <View className="flex flex-row justify-between border-b ps-4">
                <Text>סה״כ</Text>
                <Text>₪ 1,234.00</Text>
            </View>
            <Text dir="ltr" lang="en">
                Reference: INV-2026-0042 🎉
            </Text>
        </Page>
    </Document>
)
```

- It sets the paragraph direction (`text-start`/`text-end`, the order of mixed text), runs flex rows, grid and table columns from the right, maps logical sides (`ps-*`, `ms-*`, `border-s`, `start-*`) and activates the `rtl:`/`ltr:` variants. `dir="auto"` takes the direction of the first strong character: per line of a `Text`, from the first text inside for a container.
- Without any `dir`, layout runs left to right and every line of text detects its own direction, so an Arabic paragraph is still right-aligned by `text-start`.
- Copy and paste, search and text extraction read right-to-left text in logical order.

A variable font is registered once and serves every weight, width and slant its axes cover; `font-*`, `font-stretch-*` and `italic` select the instance, and `fontVariationSettings` (or `[font-variation-settings:'wght'_650]`) sets axes directly:

<!-- snippet: web/src/tests/docs/usage/i18n.tsx#variable -->

```tsx
const weights = (
    <View className="font-['Open_Sans']">
        <Text className="font-light">Light</Text>
        <Text className="font-semibold font-stretch-condensed">
            SemiBold Condensed
        </Text>
        <Text style={{ fontVariationSettings: "'wght' 650" }}>Settings</Text>
    </View>
)
```

## Errors, warnings and diagnostics

### Errors

Rendering fails with a `RentnerPdfError` for invalid documents and resources; errors your components throw pass through unchanged (with a `componentStack`).

<!-- snippet: web/src/tests/docs/usage/errors.tsx#errors -->

```tsx
import { render, RentnerPdfError } from '@rentnerkev/pdf'

function describeError(error: unknown): string {
    if (!(error instanceof RentnerPdfError)) return String(error)
    // error.code: 'INVALID_DOCUMENT', 'UNSUPPORTED_IMAGE', 'LIMIT_EXCEEDED', …
    // error.path: the IR path, for example 'pages[0].children[0]'
    // error.source: where the element was written (development JSX runtime)
    // error.componentStack: the components that were rendering
    return [`${error.code}: ${error.message}`, error.componentStack]
        .filter(Boolean)
        .join('\n')
}

let report = ''
try {
    // Text belongs inside <Text>, not directly inside a <View>.
    await render(
        <Document>
            <Page>
                <View>Loose text</View>
            </Page>
        </Document>,
    )
} catch (error) {
    report = describeError(error)
}
```

| Code                 | Meaning                                                                                      |
| -------------------- | -------------------------------------------------------------------------------------------- |
| `INVALID_DOCUMENT`   | The tree breaks a rule: text outside `Text`, an unknown prop, a duplicate `id`, a bad `href` |
| `FONT_NOT_FOUND`     | Text to draw but no font registered (`defaultFont: false` without `fonts`)                   |
| `UNSUPPORTED_FONT`   | Font bytes that cannot be read                                                               |
| `UNSUPPORTED_IMAGE`  | Image, SVG or letterhead bytes that cannot be decoded                                        |
| `UNSUPPORTED_CLASS`  | A class or value problem in `strict` mode                                                    |
| `LIMIT_EXCEEDED`     | A [limit](#limits) was hit                                                                   |
| `INCOMPLETE_RENDER`  | The React render did not complete (an error or pending `<Suspense>` boundary)                |
| `ABORTED`            | A `signal` (or `timeoutMs` of `renderToPdf`) stopped the render                              |
| `STANDARD_VIOLATION` | The selected [standard](#pdfa-and-attachments) forbids something in the document             |
| `INTERNAL`           | A bug in RentnerPDF; please report it                                                        |

`error.path` is the IR path of the node (`pages[0].children[2]`). With the development JSX runtime `error.source` names the file and line; on the React path, development builds add the component stack.

### Warnings

Problems the engine can work around are warnings in `renderDetailed()` (and `renderToPdfDetailed()`); `render()` ignores them. A problem that repeats is reported once, at its first node.

<!-- snippet: web/src/tests/docs/usage/errors.tsx#warnings -->

```tsx
import { createEngine } from '@rentnerkev/pdf'

const engine = await createEngine()
const typo = (
    <Document>
        <Page className="p-page">
            <Text className="pading-4 hover:underline">Hello</Text>
        </Page>
    </Document>
)
const { warnings } = await engine.renderDetailed(typo)
// [{ code: 'UNKNOWN_CLASS', class: 'pading-4', suggestion: 'p-4', path, source, … },
//  { code: 'IGNORED_VARIANT', class: 'hover:underline', path, source, … }]
```

Codes: `UNKNOWN_CLASS` (with a `suggestion` when one is close), `INVALID_VALUE`, `UNSUPPORTED_CLASS` (with advice), `IGNORED_VARIANT`, `NO_EFFECT`, `MISSING_GLYPH` (characters no registered font covers, each reported once), `INVALID_THEME` in `engine.themeWarnings`, and in tagged documents `UNKNOWN_ROLE` and `MISSING_ALT_TEXT`.

### Strict mode

`createEngine({ strict: true })` turns `UNKNOWN_CLASS`, `INVALID_VALUE` and `UNSUPPORTED_CLASS` into `UNSUPPORTED_CLASS` errors, and in tagged documents `UNKNOWN_ROLE` and `MISSING_ALT_TEXT` into `INVALID_DOCUMENT` errors, and `MISSING_GLYPH` into a `FONT_NOT_FOUND` error. `IGNORED_VARIANT` and `NO_EFFECT` stay warnings, so components shared with a web UI also render. Use it in development and CI to catch typos.

<!-- snippet: web/src/tests/docs/usage/errors.tsx#strict -->

```tsx
const strict = await createEngine({ strict: true })
let strictCode = ''
try {
    await strict.render(typo)
} catch (error) {
    // UNSUPPORTED_CLASS for 'pading-4'; IGNORED_VARIANT stays a warning
    if (error instanceof RentnerPdfError) strictCode = error.code
}
```

### Wrap diagnostics

`renderDetailed()` also explains page breaks the layout had to make: which node moved to the next page or was forced onto one, on which page and why.

<!-- snippet: web/src/tests/docs/usage/errors.tsx#diagnostics -->

```tsx
const { diagnostics } = await engine.renderDetailed(
    <Document>
        <Page size="A5" className="p-page">
            <View className="h-[150mm]" />
            <Keep>
                <Text role="h2">Payment terms</Text>
                <Text>
                    {'Payable within 14 days without deduction. '.repeat(6)}
                </Text>
            </Keep>
        </Page>
    </Document>,
)
// [{ page: 0, reason: 'KEEP_TOGETHER', path: 'pages[0].children[1]',
//    message: '…', source: { fileName, lineNumber, columnNumber } }]
```

Reasons: `KEEP_WITH_NEXT`, `KEEP_TOGETHER`, `KEEP_TOGETHER_TOO_TALL` (split anyway), `WIDOWS_ORPHANS`, `DOES_NOT_FIT` (also where a table breaks) and `FORCED_OVERSIZE` (taller than a page, overflows).

## Limits

The engine refuses documents beyond these limits with `LIMIT_EXCEEDED` and the path of the node (themes get warnings instead). Every document is checked on its own, also in `renderMany()`. Override single limits with `createEngine({ limits: { maxPages: 500 } })`; `Infinity` lifts one, `limits: 'unlimited'` lifts all of them for trusted batch jobs. The parsers keep fixed bounds even then (JSON nests at most 128 values, React markup 256 elements, SVGs 1,000,000 elements), so no input exhausts the stack.

| Limit                                   | Option              | Default                                                                                   |
| --------------------------------------- | ------------------- | ----------------------------------------------------------------------------------------- |
| Input (JSON or React markup)            | `maxInputBytes`     | 256 MiB                                                                                   |
| Pages                                   | `maxPages`          | 100,000                                                                                   |
| Nodes (incl. table rows/cells)          | `maxNodes`          | 10,000,000                                                                                |
| Nesting depth                           | `maxDepth`          | 60                                                                                        |
| `className` per node                    | `maxClassNameBytes` | 16 KiB                                                                                    |
| Classes per `className`                 | `maxClasses`        | 512                                                                                       |
| Assets (images, SVGs, PDFs, table data) | `maxAssetBytes`     | 256 MiB                                                                                   |
| Image pixels                            | `maxImagePixels`    | 100,000,000                                                                               |
| SVG elements (after `<use>`)            | `maxSvgElements`    | 200,000                                                                                   |
| Text per paragraph (or table cell)      | `maxTextBytes`      | 4 MiB                                                                                     |
| Font file (checked by `createEngine`)   | `maxFontBytes`      | 64 MiB                                                                                    |
| Theme CSS                               | –                   | 4 MiB and 50,000 custom properties per stylesheet; `themeFromCssFile()`: 64 files, 16 MiB |

Time limits are signals: `engine.render(document, { signal: AbortSignal.timeout(10_000) })` ([cancellation](#cancellation)).

## Performance

- **Reuse one engine** per process. It keeps fonts, parsed class strings (up to 8,192 distinct strings), shaped text runs and decoded images between renders, and owns the threads. Creating an engine per request repeats that work.
- **Render many documents with `renderMany()`** on the native backend. The engine renders `threads` documents at once (one per core by default) and shapes the paragraphs of a large document in parallel; parallel `render()` calls share the same threads, so a busy server never oversubscribes its cores. `engine.stats()` shows the renders in progress and waiting, and the cache hits:

<!-- snippet: web/src/tests/docs/usage/performance.tsx#batch -->

```tsx
import { createEngine } from '@rentnerkev/pdf'

const engine = await createEngine() // once per process, not per request

// renderMany keeps the engine's threads busy and memory bounded; with
// stopOnError the first failure ends the batch, so every result rendered.
const pdfs: Uint8Array[] = []
for await (const { pdf } of engine.renderMany(
    customers.map((customer) => <Statement customer={customer} />),
    { stopOnError: true },
)) {
    pdfs.push(pdf)
}
```

- **Large tables:** use `<Table data columns>` instead of thousands of `Row`/`Cell` elements, on both JSX paths.
- **Images:** pass the same buffer for a repeated logo; the cache (`cache.imageBytesMax`) decodes it once per engine.
- **React:** `NODE_ENV=production`; load data with `use()` before or during the render, not in effects. The own runtime adds about 0.03 ms to an invoice, React about 0.4 ms (S14 in [benchmarks](../benchmarks/README.md); indicative numbers in the [roadmap](planning/10-roadmap.md#phase-3--030-react-and-tailwind-developer-experience)).
- **Repeated texts:** labels and table values that repeat are shaped once per engine (`cache.shapedRunsMax`); the gain is a few percent, as shaping is a small part of a render.
- **WebAssembly** blocks its thread while rendering; in browsers, render in a Web Worker: `createWorkerEngine()` and `serveRenderWorker()` from `@rentnerkev/pdf/worker`, and `usePdf()` or `<PdfPreview>` from `@rentnerkev/pdf/react` for live previews ([API](planning/05-api.md#browser-preview-phase-4-round-2)).

## Playground

`bun run playground:dev` builds a local web app, serves it on `http://127.0.0.1:4173` and rebuilds it on changes; `bun run playground:build` writes a static build to `web/playground/dist`. It is a JSX editor with examples (invoice, report, data table, factories), a live PDF preview rendered by the WebAssembly engine in a Web Worker (`usePdf` with `createWorkerEngine`), and the render's warnings and wrap diagnostics. It needs `bun run build:wasm` first. It runs locally only.

The editor holds one module that imports from `@rentnerkev/pdf` (own JSX runtime and factories; not `@rentnerkev/pdf/react` or other packages) and has a default export: a `Document` element, a factory document or a component without props. The local server only transpiles the TSX; the module is evaluated on the page and rendered in the worker, so the editor stays responsive during large renders.
