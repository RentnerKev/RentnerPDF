# RentnerPDF

<p align="center">
    <img src="assets/readme/banner.png" alt="RentnerPDF, a React PDF generator" width="100%">
</p>

> Native speed. TypeScript simplicity.

<p>
    <a href="https://github.com/RentnerKev/RentnerPDF/actions/workflows/ci.yml"><img src="https://github.com/RentnerKev/RentnerPDF/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI"></a>
    <a href="https://github.com/RentnerKev/RentnerPDF/actions/workflows/codeql.yml"><img src="https://github.com/RentnerKev/RentnerPDF/actions/workflows/codeql.yml/badge.svg?branch=main" alt="CodeQL"></a>
    <a href="https://scorecard.dev/viewer/?uri=github.com/RentnerKev/RentnerPDF"><img src="https://api.scorecard.dev/projects/github.com/RentnerKev/RentnerPDF/badge" alt="OpenSSF Scorecard"></a>
    <img src="https://img.shields.io/badge/status-early_development-orange" alt="Status: early development">
    <a href="./LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="MIT license"></a>
</p>

RentnerPDF is a PDF engine for JavaScript and TypeScript with a Rust core. Describe documents with React-style components and Tailwind-style `className` utilities; the engine lays them out with real pagination and writes standards-ready PDFs – natively on Node.js and Bun, and via WebAssembly in browsers and on Cloudflare Workers.

> [!IMPORTANT]
> RentnerPDF has completed **Phase 6** (typography and i18n, the `0.6.0` feature set; the Phase 4 engine work is in, its benchmark report follows at the end of the release candidate) and is working on Phase 7 (release candidate); it is still pre-release. The engine renders documents written in JSX, with React (`@rentnerkev/pdf/react`) or with the factories: pages, views, wrapped text, images, SVGs and multi-page tables (element-based or data-driven for 10,000+ rows) styled with Tailwind classes and your app's design tokens, with block/flex/grid layout, pagination, links, bookmarks, PDF letterheads, the bundled Noto Sans fonts, right-to-left and complex scripts, font fallback, color and variable fonts, hyphenation and justification, natively or on WebAssembly. Page templates with headers, footers and page numbers, PDF/A-2/3 and PDF/UA-1 output, attachments for ZUGFeRD and a Web Worker renderer for browser previews are included. There is **no npm release yet**; to try it, build it from source (see [Development](#development)) or install packed tarballs ([usage guide](docs/usage.md#install)).

## Documentation

- [Usage guide](docs/usage.md): install, engine, components, styling and themes, tables, page templates, errors and diagnostics, limits, performance
- [Migrating from React-PDF](docs/migrating-from-react-pdf.md): component and prop mapping, what has no equivalent yet, a side-by-side invoice
- [Framework recipes](docs/recipes/README.md): Node.js (`node:http`, Express, Fastify, Hono), `Bun.serve`, TanStack Start (with the `rentnerPdf()` Vite plugin from `@rentnerkev/pdf/vite`), Next.js; each with install, configuration and its pitfall
- [Tailwind support matrix](docs/tailwind-support.md): every utility and what it does on paper
- [Benchmarks](docs/benchmarks.md): preliminary numbers for RentnerPDF against React-PDF and pdfmake on GitHub-hosted runners, losses included, with method and raw data ([harness](benchmarks/README.md)); the final numbers are measured before the release candidate
- Playground: `bun run build:wasm`, then `bun run playground:dev` serves a local JSX editor with a live PDF preview on WebAssembly at `http://127.0.0.1:4173` and rebuilds on changes; `bun run playground:build` writes a static build to `web/playground/dist` ([notes](web/playground/README.md))

## Planned features

- **Native first:** Node-API binaries for Node.js and Bun that render off the event loop and scale across cores; WebAssembly as the fallback for browsers and edge runtimes.
- **React and Tailwind DX:** own zero-dependency JSX runtime, full React integration (hooks, context, Suspense), `className` with Tailwind v4 semantics, IntelliSense, `clsx`/`tailwind-merge` compatibility and shared design tokens.
- **Pagination built for business documents:** flexbox/grid, multi-page tables with repeated headers, running totals, keep rules, widows/orphans, headers and footers.
- **Standards:** PDF/A, PDF/UA-1 tagging and ZUGFeRD/Factur-X-ready attachments.
- **Supply-chain hygiene:** zero runtime dependencies, no install scripts, provenance for every package.

The architecture, decisions and roadmap are documented in [docs/planning](docs/planning/README.md).

## Quick start (pre-release)

Write documents as components with the own JSX runtime (no React needed) and render them to a `Uint8Array`:

```tsx
/** @jsxImportSource @rentnerkev/pdf */
import { readFile } from 'node:fs/promises'
import {
    createContext,
    Document,
    Image,
    Keep,
    Page,
    PageBreak,
    render,
    Text,
    useContext,
    View,
} from '@rentnerkev/pdf'

const logo = await readFile('logo.png') // images are bytes: PNG, JPEG, GIF, WebP

const Accent = createContext('text-teal-700')

function Heading({ children }: { children: string }) {
    const accent = useContext(Accent)
    return (
        <Text role="h1" className={`text-2xl font-bold ${accent}`}>
            {children}
        </Text>
    )
}

// Components run inside render(), so they may be async and load their data.
async function Invoice({ id }: { id: string }) {
    const invoice = await loadInvoice(id)
    return (
        <Document title={`Invoice ${invoice.number}`} lang="de-DE">
            <Page size="A4" className="p-page">
                <View className="flex items-start justify-between">
                    <Heading>{`Invoice ${invoice.number}`}</Heading>
                    <Image src={logo} alt="Logo" className="w-32" />
                </View>
                <Keep className="mt-4">
                    <Text className="text-sm text-gray-600">
                        Customer: {invoice.customer}
                    </Text>
                </Keep>
                <PageBreak />
                <Text>Terms and conditions</Text>
            </Page>
        </Document>
    )
}

const pdf: Uint8Array = await render(<Invoice id="2026-001" />)
```

- **JSX setup:** the per-file pragma above, or `"jsx": "react-jsx"` and `"jsxImportSource": "@rentnerkev/pdf"` in a tsconfig (for example for a `pdf/` folder). The development runtime (`react-jsxdev`, Bun's default) records where each element was written, so errors and warnings point at your JSX.
- **Engines:** `render()` lazily creates and reuses a default engine. For your own fonts or `strict` class checking, create one with `createEngine({ fonts, strict })` and call `engine.render()`, `engine.renderDetailed()` (page count, warnings and wrap diagnostics) or `engine.renderSync()` (synchronous components only).
- **Headers, footers and page numbers:** `<Page header={…} footer={<Text>Page <PageNumber /> of <TotalPages /></Text>}>` repeats them on every page of the template, inside the page padding. `first`, `odd`, `even` and `last` change header, footer or letterhead on those pages (`first={{ header: null }}`), `numbering={{ start: 1, format: 'lowerRoman' }}` restarts or restyles the numbers (also as PDF page labels), and `<TotalPages scope="section" />` counts the template's pages. Running headers: `<Text role="h2" marker="chapter">Results</Text>` sets a marker that `<Marker name="chapter" />` shows on the pages it is in effect.
- **Wrap diagnostics:** `renderDetailed()` returns `diagnostics`: which node moved to the next page or was forced onto one, on which page and why (`KEEP_WITH_NEXT`, `KEEP_TOGETHER`, `WIDOWS_ORPHANS`, `DOES_NOT_FIT`, `FORCED_OVERSIZE`, …), with the JSX source of the node.
- **Native or WebAssembly:** `createEngine({ backend })` takes `'auto'` (default: the native addon where it loads, else WebAssembly), `'native'` or `'wasm'`. The WebAssembly engine comes from `@rentnerkev/pdf-wasm`, renders the same bytes and runs on the calling thread.
- **Browser previews:** `createWorkerEngine({ worker })` from `@rentnerkev/pdf/worker` renders on WebAssembly in a Web Worker that calls `serveRenderWorker()`, so the page stays responsive; `usePdf(<Invoice invoice={invoice} />, { engine })` and `<PdfPreview>` from `@rentnerkev/pdf/react` keep a live preview with debounced, cancellable renders ([API](docs/planning/05-api.md#browser-preview-phase-4-round-2)).
- **Batches, streams and cancellation:** the native engine renders on its own threads (`threads`, one per core); `engine.renderMany(documents)` yields results in input order with bounded memory, `engine.renderToStream()` returns a `ReadableStream`, and every render takes a `signal` (`ABORTED`). Limits for untrusted input are configurable (`limits`, or `'unlimited'` for trusted jobs). `engine.registerFont()` adds fonts while the engine runs, and `engine.close()` (or `await using`) releases it.
- **Images:** `Image` takes the file's bytes (`Uint8Array` or `ArrayBuffer`), never a path or URL. It sizes like an HTML `<img>` with Tailwind's preflight: natural size (one image pixel is one CSS pixel), at most the container's width, aspect ratio kept; `object-contain`/`object-cover` fit it into a box with both sizes set. The same buffer used twice is sent and embedded once, and the engine keeps decoded images by content for later renders (`createEngine({ cache: { imageBytesMax } })`, 64 MiB by default).
- **SVG:** `Svg` takes markup as a string or `.svg` bytes and draws it as vectors, sized like an image; text in it uses your fonts. Nothing outside the markup is loaded.
- **Links and bookmarks:** `Link href="https://…"` (or `mailto:`, `tel:`) opens a URI, `Link href="#terms"` jumps to the node with `id="terms"` (or an `Anchor`). Text with a heading role (`role="h1"` … `"h6"`) becomes a bookmark; `bookmark` adds, renames or (`false`) removes one.
- **Letterheads:** `Page letterhead={{ src: pdfBytes }}` draws a page of an existing PDF behind every page, for company stationery.
- **Metadata:** `Document` takes `title`, `author`, `subject`, `keywords`, `lang`, `creator` and an optional `creationDate`; without it the output has no date and stays byte-identical.
- **Tables:** `<Table columns={[{ width: '1fr' }, { width: '30mm', align: 'right', sum: true, format: { minorUnits: 2, decimal: ',', group: '.', suffix: ' €' } }]}>` with `<Row header>`, `<Row>` and `<Row footer>` of `<Cell>`s. Columns take lengths, percentages, `fr` and `auto` (sized from the content); cells span columns and rows (`colSpan`, `rowSpan`), align with `align-top`/`align-middle`/`align-bottom`, and `<Cell value={1250} />` shows minor units in the column's format. Tables break between rows, repeat header and footer rows on every page, stripe with `odd:`/`even:` and add carried-forward and brought-forward rows with `runningTotals={{ carryForwardLabel: 'Übertrag', broughtForwardLabel: 'Übertrag' }}`.
- **Data tables:** `<Table data={items} columns={columns} rowClassName="odd:bg-gray-50" footer={{ label: 'Total' }} />` with `columns` typed as `satisfies TableColumn<Item>[]` (`key`, `header`, `width`, `align`, `className`, and `format`/`sum` for amounts in minor units). The rows cross into the engine as compact columns instead of 60,000 elements and are laid out like `Row`/`Cell` tables, with repeated headers, running totals and a totals footer; a 10,000-row table renders in about 0.6 s natively (S4).
- **Page flow:** `PageBreak` starts the following content on a new page; `Keep` keeps its children on one page when they fit (`withNext` also keeps it with the box after it).
- **Context:** `createContext`/`useContext` work like in React. In an `async` component, read context before the first `await`.
- **Text:** `Text` concatenates strings and numbers and fills in `PageNumber`, `TotalPages` and `Marker`; other nested elements inside `Text` are not supported yet.
- **Without JSX:** the factories build the same document: `document({ title }, [page({ size: 'A4' }, [text({ className: 'text-2xl' }, 'Invoice')])])`. `renderToIr(element)` returns that IR for logging and snapshots.

### With React

In a React project (React 19, for example a TanStack Start server function), import the same components from `@rentnerkev/pdf/react` and keep the project's JSX setup. Hooks, context, `use()` and Suspense work as in server rendering; `react` and `react-dom` are optional peer dependencies.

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

const engine = await createEngine()
const Accent = createContext('text-teal-700')

const columns = [
    { key: 'name', header: 'Item', width: '1fr' },
    {
        key: 'cents',
        header: 'Amount',
        align: 'right',
        sum: true,
        format: { minorUnits: 2, decimal: ',', group: '.', suffix: ' €' },
    },
] satisfies TableColumn<Item>[]

function Invoice({ invoice }: { invoice: Promise<InvoiceData> }) {
    const data = use(invoice) // renderToPdf waits for the data
    return (
        <Document title={`Invoice ${data.number}`} lang="de-DE">
            <Page
                size="A4"
                className="p-page"
                footer={
                    <Text className="text-xs text-right">
                        Page <PageNumber /> of <TotalPages />
                    </Text>
                }
            >
                <Text role="h1" className={`text-2xl ${useContext(Accent)}`}>
                    Invoice {data.number}
                </Text>
                <Table
                    data={data.items}
                    columns={columns}
                    footer={{ label: 'Total' }}
                />
            </Page>
        </Document>
    )
}

// In a server function or route handler:
const pdf = await renderToPdf(<Invoice invoice={loadInvoice(id)} />, {
    engine,
    timeoutMs: 10_000,
})
return new Response(pdf, { headers: { 'content-type': 'application/pdf' } })
```

- **Same props, both paths:** switching a file between the own runtime and React is an import change; both render byte-identical PDFs. The engine's fonts and theme (`createEngine({ theme })`, see [Tailwind setup](#tailwind-setup-pre-release)) apply to both.
- **Data:** load it with `use()`, not with `async` components. Every error React reports fails the render (also inside `<Suspense>`, so no PDF with a fallback ships), with React's `componentStack`; `timeoutMs` and `signal` abort a render that waits too long (`ABORTED`).
- **Production:** run servers with `NODE_ENV=production`. React's development build is about five times slower on element-heavy documents; large tables belong in `<Table data columns>` either way.

## Tailwind setup (pre-release)

`className` follows Tailwind CSS v4: units like the browser, print units everywhere (`w-[42mm]`), arbitrary values, variants with a meaning on paper (`odd:`, `last:`, `print:`) and "last class wins" like `tailwind-merge`. The [support matrix](docs/tailwind-support.md) lists every utility and what it does on paper; it is generated from the engine's tables.

**Design tokens.** Read your app's Tailwind CSS so PDFs use the same colors, sizes and spacing:

```ts
import { createEngine } from '@rentnerkev/pdf'
import { themeFromCssFile } from '@rentnerkev/pdf/node'

const engine = await createEngine({
    theme: [
        await themeFromCssFile('src/styles.css'), // follows ./ and @rentnerkev/* imports
        { '--color-brand': '#0f766e' }, // optional JS overrides, applied last
    ],
})
console.log(engine.themeWarnings) // [] for a sound theme
```

The engine reads `@theme` blocks, custom properties on `:root` and on `.rentner-pdf` (configurable with `scopes`), and `@media print` blocks; it never runs Tailwind. Keep dark web values on `:root` and paper values in `.rentner-pdf`; the shared `--rentner-*` tokens default to paper colors. `themeFromCss(css)` takes CSS text in any runtime, `rootFontSize` changes what `1rem` is. Problems in the CSS never throw: they are `INVALID_THEME` warnings in `engine.themeWarnings`.

**IntelliSense.** Install [Tailwind CSS IntelliSense](https://marketplace.visualstudio.com/items?itemName=bradlc.vscode-tailwindcss) and:

- in a React/Tailwind project, add one line after `@import 'tailwindcss';` in your CSS entry: `@import '@rentnerkev/pdf/tailwind.css';`
- in a Bun/Node service without a frontend, run `bun add -d tailwindcss` and create an editor-only `pdf.css` with both imports and your `@theme` tokens (`themeFromCssFile('pdf.css')` reuses it);
- for `cn()`, `clsx()` and table props, add to `.vscode/settings.json`:

```json
{
    "tailwindCSS.classFunctions": ["cn", "clsx", "twMerge"],
    "tailwindCSS.classAttributes": [
        "class",
        "className",
        "rowClassName",
        "headerClassName",
        "cellClassName"
    ],
    "tailwindCSS.experimental.classRegex": ["[cC]lassName:\\s*['\"]([^'\"]*)"]
}
```

The `classRegex` line covers `className` keys inside objects: data-table `columns`, `footer` and `runningTotals`, and the factories' props. Completions and hovers then include the print utilities (`keep-with-next`, `widows-2`, `repeat-header`) and the tokens `bg-paper`, `text-ink` and `p-page`. The language server needs a few seconds after the editor starts before the first suggestions appear.

**tailwind-merge.** `cn()` works unchanged. To let `twMerge` dedupe the print utilities too:

```ts
import { extendTailwindMerge } from 'tailwind-merge'
import {
    rentnerPdfMergeConfig,
    type RentnerPdfClassGroupId,
} from '@rentnerkev/pdf/tailwind-merge'

export const twMerge = extendTailwindMerge<RentnerPdfClassGroupId>(
    rentnerPdfMergeConfig,
)
```

## Development

Requirements: [Bun](https://bun.com) 1.4.5 and [rustup](https://rustup.rs). The Rust toolchain is pinned in `core/rust-toolchain.toml`.

```bash
bun install --frozen-lockfile
cargo install wasm-bindgen-cli --version 0.2.130 --locked
bun run build:native:debug
bun run build:wasm:debug
bun run test
bun run verify
```

The WebAssembly tests load the local build from `bun run build:wasm` (wasm-bindgen must match the version in `core/Cargo.lock`).

| Path             | Content                                                                                              |
| ---------------- | ---------------------------------------------------------------------------------------------------- |
| `web/src`        | TypeScript package source and tests                                                                  |
| `web/playground` | Local playground app (React UI, examples): `bun run playground:dev`, `bun run playground:build`      |
| `core/`          | Rust workspace: `rentnerpdf` (engine), `rentnerpdf-napi` (Node-API), `rentnerpdf-wasm` (WebAssembly) |
| `.github/`       | Workflows, automation scripts and their tests                                                        |
| `docs`           | Usage guide, migration notes, recipes, Tailwind support matrix                                       |
| `docs/planning`  | Architecture and planning documents                                                                  |

See [CONTRIBUTING](.github/CONTRIBUTING.md) for the full workflow.

## Security and support

- [Security policy](SECURITY.md) – report vulnerabilities privately.
- [Support](.github/SUPPORT.md) and [Code of Conduct](.github/CODE_OF_CONDUCT.md).

## License

[MIT](LICENSE) © RentnerKev
